use std::{future, pin::Pin, sync::nonpoison::Mutex, thread};

use anyhow::anyhow;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Default)]
pub struct Module {
	is_started: Mutex<bool>,
}

impl super::Module for Module {
	fn name() -> &'static str
	where
		Self: Sized,
	{
		"bar"
	}

	fn run(
		&self,
		token: CancellationToken,
	) -> Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>> {
		if *self.is_started.lock() {
			return Box::pin(future::ready(Err(anyhow!("bar can only be started once"))));
		}

		let handle = Handle::current();
		let result = thread::Builder::new()
			.name("gtk".to_owned())
			.spawn(move || {
				let _guard = handle.enter();
				tryfol_bar::run();
			});
		match result {
			Ok(_) => {
				*self.is_started.lock() = true;
				Box::pin(async {
					token.cancelled_owned().await;
					Err(anyhow!("bar can't be stopped"))
				})
			}
			Err(e) => Box::pin(future::ready(Err(e.into()))),
		}
	}
}

impl Module {
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}
}
