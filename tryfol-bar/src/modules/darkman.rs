use std::{cell::RefCell, iter, process::Stdio};

use ashpd::desktop::settings::{ColorScheme, Settings};
use futures::{StreamExt, stream};
use gtk4::{
	gdk::Monitor,
	glib::{self, clone},
	prelude::*,
};
use log::error;
use tokio::process::Command;

use crate::MainWindow;

state! {
	State,
	text: RefCell<String>
}

pub struct Module {
	state: State,
}

impl Module {
	pub fn new() -> Self {
		let state = State::new();

		glib::spawn_future_local(clone!(
			#[strong]
			state,
			async move {
				let settings = match Settings::new().await {
					Ok(x) => x,
					Err(e) => {
						error!("Couldn't connect to the settings portal: {e:?}");
						return;
					}
				};
				// the stream will stop on error (and probably if darkman is restarted)
				loop {
					let events = match settings.receive_color_scheme_changed().await {
						Ok(x) => x,
						Err(e) => {
							error!("Couldn't get color scheme events: {e:?}");
							return;
						}
					};
					// get the color scheme after creating the stream to be sure not to miss any change
					let color_scheme = match settings.color_scheme().await {
						Ok(x) => x,
						Err(e) => {
							error!("Couldn't get color scheme: {e:?}");
							return;
						}
					};
					let mut events = stream::iter(iter::once(color_scheme)).chain(events);
					while let Some(color_scheme) = events.next().await {
						state.set_text(match color_scheme {
							ColorScheme::NoPreference => "?",
							ColorScheme::PreferDark => "󰖙",
							ColorScheme::PreferLight => "",
						});
					}
				}
			}
		));

		Self { state }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		self.state
			.bind_property("text", &main.darkman, "label")
			.sync_create()
			.build();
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
				Err(e) => error!("Failed to run darkman: {e:?}"),
			}
		});
	}

	fn remove_monitor(&self, _main: &MainWindow) {}
}
