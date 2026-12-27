use std::{collections::HashMap, io, time::Duration};

use async_stream::stream;
use futures::{Stream, StreamExt, stream};
use tokio::{
	spawn,
	sync::{RwLock, RwLockReadGuard, RwLockWriteGuard, broadcast::error::RecvError},
	task::JoinHandle,
	time::timeout,
};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, error, info_span, level_filters::LevelFilter};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use tryfol_daemon::{
	modules::{Module, bar},
	tracing::LogStore,
};
use tryfol_ipc::daemon_control::{
	self, LogsError, ModuleStatus, Server, StartError, StatusError, StopError,
};

type ModulesMap = HashMap<String, Box<dyn Module + Send + Sync>>;
type RunningModulesMap = HashMap<String, ModuleState>;

struct App {
	modules: RwLock<ModulesMap>,
	running_modules: RwLock<RunningModulesMap>,
	log_store: LogStore,
}

enum ModuleState {
	Running(CancellationToken, JoinHandle<anyhow::Result<()>>),
	Stopping,
	Crashed,
}

#[tokio::main]
async fn main() -> () {
	let app = App::new();

	app.register(bar::Module::new()).await;

	let Err(e) = app.run().await;
	error!("{e:?}");
}

impl App {
	pub fn new() -> Self {
		let log_store = LogStore::default();
		tracing_subscriber::registry()
			.with(LevelFilter::INFO)
			.with(tracing_subscriber::fmt::layer())
			.with(log_store.layer())
			.init();

		Self {
			modules: RwLock::default(),
			running_modules: RwLock::default(),
			log_store,
		}
	}

	pub async fn register<T: Module + Send + Sync + 'static>(&self, module: T) {
		self.modules
			.write()
			.await
			.insert(T::name().to_string(), Box::new(module));
	}

	pub async fn run(self) -> io::Result<!> {
		// drop RwLock guard at the end of the scope
		{
			let mut running_modules = self.running_modules.write().await;
			let modules = self.modules.read().await;
			for module in modules.keys().cloned() {
				// the only error that can be returned from start_module is StartError::NotFound,
				// which isn't possible here
				let _ = Self::start_module(module, &modules, &mut running_modules);
			}
		}
		self.serve().await
	}

	fn start_module(
		name: String,
		modules: &RwLockReadGuard<'_, ModulesMap>,
		running_modules: &mut RwLockWriteGuard<'_, RunningModulesMap>,
	) -> Result<(), StartError> {
		modules
			.get(&name)
			.map_or(Err(StartError::NotFound), |module| {
				let token = CancellationToken::new();

				let future = module.run(token.clone());
				let handle = spawn(
					async {
						if let Err(e) = future.await {
							error!("{e:?}");
							return Err(e);
						}
						Ok(())
					}
					.instrument(info_span!("module", module = name)),
				);
				running_modules.insert(name, ModuleState::Running(token, handle));
				Ok(())
			})
	}
}

impl daemon_control::Server for App {
	#[expect(clippy::significant_drop_tightening, reason = "false positive")]
	async fn start(&self, module: String) -> Result<(), StartError> {
		let mut running_modules = self.running_modules.write().await;
		let is_running = match running_modules.get(&module) {
			Some(ModuleState::Running(_, handle)) => !handle.is_finished(),
			Some(ModuleState::Stopping) => true,
			Some(ModuleState::Crashed) | None => false,
		};
		if is_running {
			return Err(StartError::AlreadyRunning);
		}
		Self::start_module(module, &self.modules.read().await, &mut running_modules)
	}

	#[expect(
		clippy::significant_drop_tightening,
		reason = "I don't think I can tighten it more"
	)]
	async fn stop(&self, module: String) -> Result<(), StopError> {
		let mut running_modules = self.running_modules.write().await;
		let (module_key, token, handle) = match running_modules.remove_entry(&module) {
			Some((module, ModuleState::Running(token, handle))) => (module, token, handle),
			Some((module, state @ (ModuleState::Stopping | ModuleState::Crashed))) => {
				running_modules.insert(module, state);
				return Err(StopError::NotRunning);
			}
			None => {
				return Err(if self.modules.read().await.contains_key(&module) {
					StopError::NotRunning
				} else {
					StopError::NotFound
				});
			}
		};
		if handle.is_finished() {
			if !matches!(handle.await, Ok(Ok(()))) {
				running_modules.insert(module_key, ModuleState::Crashed);
			}
			return Err(StopError::NotRunning);
		}
		running_modules.insert(module_key, ModuleState::Stopping);
		drop(running_modules);

		token.cancel();
		let abort_handle = handle.abort_handle();
		// don't hold running_modules over this (potentially) 10 seconds operation
		let result = timeout(Duration::from_secs(10), handle).await;
		let mut running_modules = self.running_modules.write().await;
		running_modules.remove(&module);
		result.map_or_else(
			|_| {
				abort_handle.abort();
				Err(StopError::ForceStopped)
			},
			|result| {
				if let Err(e) = result
					.map_err(|e| e.to_string())
					.and_then(|x| x.map_err(|e| e.to_string()))
				{
					running_modules.insert(module, ModuleState::Crashed);
					Err(StopError::ModuleError(e))
				} else {
					Ok(())
				}
			},
		)
	}

	#[expect(
		clippy::significant_drop_tightening,
		reason = "I don't think I can tighten it more"
	)]
	async fn status(&self, module: String) -> Result<ModuleStatus, StatusError> {
		let mut running_modules = self.running_modules.write().await;
		if let Some(state) = running_modules.get_mut(&module) {
			let handle = match state {
				ModuleState::Running(_, handle) => handle,
				ModuleState::Crashed => return Ok(ModuleStatus::Crashed),
				ModuleState::Stopping => return Ok(ModuleStatus::Stopping),
			};
			if !handle.is_finished() {
				return Ok(ModuleStatus::Running);
			}

			if matches!(handle.await, Ok(Ok(()))) {
				running_modules.remove(&module);
				Ok(ModuleStatus::Stopped)
			} else {
				running_modules.insert(module, ModuleState::Crashed);
				Ok(ModuleStatus::Crashed)
			}
		} else if self.modules.read().await.contains_key(&module) {
			Ok(ModuleStatus::Stopped)
		} else {
			Err(StatusError::NotFound)
		}
	}

	async fn logs(
		&self,
		module: String,
		lines: Option<u64>,
	) -> Result<impl Stream<Item = String>, LogsError> {
		if !self.modules.read().await.contains_key(&module) {
			return Err(LogsError::NotFound);
		}

		let (stored, mut rx) = self.log_store.tail(module, lines);
		Ok(stream::iter(stored).chain(stream! {
			loop {
				yield match rx.recv().await {
					Ok(x) => x,
					Err(RecvError::Lagged(count)) => format!("Receiver lagged ! Missing {count} log lines"),
					Err(RecvError::Closed) => break,
				}
			}
		}))
	}
}
