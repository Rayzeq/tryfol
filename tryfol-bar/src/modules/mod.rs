use gtk4::gdk::Monitor;
use log::error;
use tokio::sync::OnceCell;
use zbus::Connection;

use crate::MainWindow;

mod audio;
mod brightness;
mod clock;
mod darkman;
mod hyprland;
pub mod mpris;
pub mod power;
pub mod psutil;
pub mod systray;

pub use audio::Module as Audio;
pub use brightness::Module as Brightness;
pub use clock::Module as Clock;
pub use darkman::Module as Darkman;
pub use hyprland::Module as Hyprland;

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
