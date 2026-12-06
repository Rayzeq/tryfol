use gtk4::gdk::Monitor;

use crate::MainWindow;

pub mod audio;
pub mod clock;
pub mod hyprland;
pub mod mpris;
pub mod power;
pub mod psutil;
pub mod systray;

pub trait Module {
	fn add_monitor(&self, monitor: &Monitor, main: &MainWindow);
	fn remove_monitor(&self, main: &MainWindow);
}
