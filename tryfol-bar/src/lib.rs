#![feature(try_blocks)]
// gio's futures are not send, so ours can't be either
#![allow(clippy::future_not_send)]

use std::{
	backtrace::Backtrace,
	cell::RefCell,
	collections::HashMap,
	env,
	rc::Rc,
	sync::atomic::{AtomicBool, Ordering},
};

use gml_macros::import_gml;
use gtk4::{
	Application, CssProvider,
	gdk::{Display, Monitor},
	glib,
	glib::{LogLevel, clone},
	prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use log::{debug, error, info, warn};

#[macro_use]
mod state;
mod backend;
mod bluetooth;
mod extensions;
mod modules;
mod network;
mod things;

pub use extensions::*;
use modules::*;

import_gml! {
	pub struct MainWindow from "main.gml" {
		app: &Application,
	}
}

struct State {
	windows: HashMap<Monitor, MainWindow>,
	modules: Vec<Box<dyn Module>>,
}

fn run_ui(app: &Application) {
	let display = Display::default().expect("Could not connect to a display");
	let monitors = display.monitors();

	let spawn_bar = {
		let app = app.clone();
		move |state: &Rc<RefCell<State>>, monitor: &Monitor| {
			let mut state_ref = state.borrow_mut();
			if state_ref.windows.contains_key(monitor) {
				return;
			}
			let main = create_window(&app, monitor, &state_ref.modules);
			state_ref.windows.insert(monitor.clone(), main);

			monitor.connect_invalidate(clone!(
				#[strong]
				state,
				move |monitor| {
					let mut state = state.borrow_mut();
					let main = state.windows.remove(monitor).unwrap();
					for module in &mut state.modules {
						module.remove_monitor(&main);
					}
					main.root.close();
				}
			));
		}
	};

	let state: Rc<RefCell<State>> = Rc::new(RefCell::new(State {
		windows: HashMap::new(),
		modules: vec![
			Box::new(modules::Hyprland::new()),
			Box::new(modules::Clock::new()),
			Box::new(modules::Audio::new()),
			Box::new(modules::Darkman::new()),
			Box::new(modules::Brightness::new()),
			Box::new(modules::Battery::new()),
			Box::new(modules::Psutil::new()),
		],
	}));
	for monitor in monitors.iter::<Monitor>() {
		let monitor = monitor.unwrap();
		spawn_bar(&state, &monitor);
	}

	monitors.connect_items_changed(move |list, position, removed, added| {
		if added == 0 {
			return;
		}

		let end_index = if removed == added {
			position + added
		} else {
			list.n_items()
		};
		for i in position..end_index {
			if let Some(object) = list.item(i) {
				spawn_bar(&state, &object.downcast().unwrap());
			}
		}
	});
}

static IS_FIRST: AtomicBool = AtomicBool::new(true);

fn create_window(app: &Application, monitor: &Monitor, modules: &[Box<dyn Module>]) -> MainWindow {
	let main = MainWindow::new(app);
	let root = &main.root;

	root.init_layer_shell();
	root.set_layer(Layer::Top);
	root.set_monitor(Some(monitor));
	root.auto_exclusive_zone_enable();
	// needed for keyboard modifiers on mouse events
	root.set_keyboard_mode(KeyboardMode::OnDemand);

	root.set_anchor(Edge::Left, true);
	root.set_anchor(Edge::Right, true);
	root.set_anchor(Edge::Top, true);

	if IS_FIRST.load(Ordering::Relaxed) {
		mpris::Module::init(&main);
		systray::init(&main.systray);
		bluetooth::init(&main);
		network::init(&main);
		IS_FIRST.store(false, Ordering::Relaxed);
	}

	for module in modules {
		module.add_monitor(monitor, &main);
	}

	root.present();
	main
}

fn load_css(_: &Application) {
	let css = grass::from_path(
		"/mnt/Storage/Projects/tryfol/tryfol-bar/src/style.scss",
		&grass::Options::default(),
	)
	.expect("invalid css");

	let provider = CssProvider::new();
	provider.load_from_string(&css);
	gtk4::style_context_add_provider_for_display(
		&Display::default().expect("could not connect to a display"),
		&provider,
		gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
	);
}

fn setup_gtk_logging() {
	glib::log_set_default_handler(|domain, level, message| {
		let domain_str = domain.unwrap_or("No domain");
		match level {
			LogLevel::Error => error!(target: domain_str, "{message}"),
			LogLevel::Critical => warn!(target: domain_str, "[CRITICAL] {message}"),
			LogLevel::Warning => warn!(target: domain_str, "{message}"),
			LogLevel::Message => {
				let domain = domain.map_or_else(String::new, |domain| format!("{domain}: "));
				eprintln!("{domain}{message}");
			}
			LogLevel::Info => info!(target: domain_str, "{message}"),
			LogLevel::Debug => debug!(target: domain_str, "{message}"),
		}
		if matches!(
			level,
			LogLevel::Error | LogLevel::Critical | LogLevel::Warning
		) {
			eprintln!("Backtrace:\n{}", Backtrace::force_capture());
		}
	});
}

pub fn run() -> glib::ExitCode {
	unsafe {
		env::set_var("RUST_BACKTRACE", "1");
	}
	// simple_logger::init_with_level(log::Level::Warn).unwrap();
	setup_gtk_logging();

	let app = Application::builder()
		.application_id("me.rayzeq.Tryfol")
		.build();

	app.connect_startup(load_css);
	app.connect_activate(run_ui);

	// let rt = tokio::runtime::Builder::new_multi_thread()
	// 	.thread_name("main-async-runtime")
	// 	.enable_all()
	// 	.build()
	// 	.expect("Failed to initialize tokio runtime");
	// let _g = rt.handle().enter();

	app.run()
}
