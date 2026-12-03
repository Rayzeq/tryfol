use std::process::Stdio;

use gtk::{glib, prelude::*};
use gtk4 as gtk;
use log::error;
use tokio::process::Command;

use crate::MainWindow;

pub fn init(main: &MainWindow) {
	main.darkman.connect_clicked(|_| {
		match Command::new("darkman")
			.arg("toggle")
			.stdout(Stdio::null())
			.spawn()
		{
			Ok(mut child) => {
				// Prevent zombie process
				glib::spawn_future_local(async move { child.wait().await });
			}
			Err(e) => error!("Failed to run darkman: {}", e),
		}
	});
}
