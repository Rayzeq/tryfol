// gio's futures are not send, so ours can't be either
#![allow(clippy::future_not_send)]

use std::env;

use gml_macros::import_gml;
use gtk::{Application, CssProvider, gdk::Display, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

mod audio;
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

fn left_modules(main: &MainWindow) {
	hyprland::Modules::init(&main.workspaces, &main.window);
	mpris::Module::init(main);
	systray::init(&main.systray);
}

fn right_modules(main: &MainWindow) {
	bluetooth::init(main);
	network::init(main);
	psutil::Modules::init(main);
	power::init(main);
	audio::init(main);
	powerbutton::init(main);
}

fn create_window(app: &Application) {
	let main = MainWindow::new(app);
	let root = &main.root;

	root.init_layer_shell();
	root.set_layer(Layer::Top);
	root.auto_exclusive_zone_enable();

	root.set_anchor(Edge::Left, true);
	root.set_anchor(Edge::Right, true);
	root.set_anchor(Edge::Top, true);

	root.present();

	left_modules(&main);
	clock::init(&main);
	right_modules(&main);
}

fn load_css(_: &Application) {
	let css = grass::from_path(
		"/mnt/Storage/Projects/tryfol/tryfol-bar/src/style.scss",
		&grass::Options::default(),
	)
	.expect("invalid css");

	let provider = CssProvider::new();
	provider.load_from_string(&css);
	gtk::style_context_add_provider_for_display(
		&Display::default().expect("could not connect to a display"),
		&provider,
		gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
	);
}

fn main() -> glib::ExitCode {
	unsafe {
		env::set_var("RUST_BACKTRACE", "1");
	}
	simple_logger::init_with_level(log::Level::Warn).unwrap();

	let app = Application::builder()
		.application_id("me.rayzeq.Tryfol")
		.build();

	app.connect_startup(load_css);
	app.connect_activate(create_window);

	let rt = tokio::runtime::Builder::new_multi_thread()
		.thread_name("main-async-runtime")
		.enable_all()
		.build()
		.expect("Failed to initialize tokio runtime");
	let _g = rt.handle().enter();

	app.run()
}
