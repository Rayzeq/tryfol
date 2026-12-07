use gtk4::gdk::Monitor;

use crate::MainWindow;

mod audio;
mod clock;
mod darkman;
mod hyprland;
pub mod mpris;
pub mod power;
pub mod psutil;
pub mod systray;

pub use audio::Module as Audio;
pub use clock::Module as Clock;
pub use darkman::Module as Darkman;
pub use hyprland::Module as Hyprland;

pub trait Module {
	fn add_monitor(&self, monitor: &Monitor, main: &MainWindow);
	fn remove_monitor(&self, main: &MainWindow);
}
