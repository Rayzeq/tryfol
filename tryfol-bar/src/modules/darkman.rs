use std::{cell::RefCell, iter, process::Stdio, rc::Rc};

use ashpd::desktop::settings::{ColorScheme, Settings};
use futures::{StreamExt, stream};
use gtk4::{
	Button,
	gdk::Monitor,
	glib::{self, clone},
	prelude::*,
};
use log::error;
use tokio::process::Command;

use crate::MainWindow;

pub struct Module {
	last_icon: Rc<RefCell<Option<&'static str>>>,
	buttons: Rc<RefCell<Vec<Button>>>,
}

impl Module {
	pub fn new() -> Self {
		let last_icon: Rc<RefCell<Option<&'static str>>> = Rc::default();
		let buttons: Rc<RefCell<Vec<Button>>> = Rc::default();

		glib::spawn_future_local(clone!(
			#[strong]
			last_icon,
			#[strong]
			buttons,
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
						let icon = match color_scheme {
							ColorScheme::NoPreference => "?",
							ColorScheme::PreferDark => "󰖙",
							ColorScheme::PreferLight => "",
						};
						last_icon.borrow_mut().replace(icon);
						for button in &*buttons.borrow_mut() {
							button.set_label(icon);
						}
					}
				}
			}
		));

		Self { last_icon, buttons }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		self.buttons.borrow_mut().push(main.darkman.clone());
		if let Some(icon) = &*self.last_icon.borrow() {
			main.darkman.set_label(icon);
		}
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

	fn remove_monitor(&self, main: &MainWindow) {
		let mut buttons = self.buttons.borrow_mut();
		if let Some(index) = buttons.iter().position(|b| *b == main.darkman) {
			buttons.swap_remove(index);
		}
	}
}
