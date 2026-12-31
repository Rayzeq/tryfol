use gtk4::gdk::Monitor;
use log::error;
use tokio::sync::OnceCell;
use zbus::Connection;

use crate::MainWindow;

mod audio;
mod battery;
mod brightness;
mod clock;
mod darkman;
mod hyprland;
pub mod mpris;
mod psutil;
pub mod systray;

static SYSTEM_BUS: OnceCell<Connection> = OnceCell::const_new();

async fn system_bus() -> Option<&'static Connection> {
	match SYSTEM_BUS.get_or_try_init(Connection::system).await {
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't connect to system bus: {e:?}");
			None
		}
	}
}

pub trait Module {
	fn add_monitor(&self, monitor: &Monitor, main: &MainWindow);
	fn remove_monitor(&self, main: &MainWindow);
}

pub fn get_all() -> Vec<Box<dyn Module>> {
	vec![
		Box::new(audio::Module::new()),
		Box::new(battery::Module::new()),
		Box::new(brightness::Module::new()),
		Box::new(clock::Module::new()),
		Box::new(darkman::Module::new()),
		Box::new(hyprland::Module::new()),
		Box::new(psutil::Module::new()),
	]
}
