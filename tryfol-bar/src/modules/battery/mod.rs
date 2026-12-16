use std::cell::{Cell, RefCell};

use futures::{StreamExt, select};
use gtk::{
	glib::{self, ControlFlow, StrV},
	prelude::*,
};
use gtk4::{self as gtk, gdk::Monitor, glib::clone};
use log::error;
use tokio::sync::OnceCell;

use crate::{
	MainWindow,
	modules::{battery::upower::DeviceWarningLevel, system_bus},
};

mod upower;

use upower::{DeviceProxy, DeviceState};

static BATTERY_PATH: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
static BATTERY: OnceCell<DeviceProxy> = OnceCell::const_new();

state! {
	State,
	main_text: RefCell<String>,
	main_classes: RefCell<StrV>,
	time_text: RefCell<String>,
	time_visible: Cell<bool>,
	health_text: RefCell<String>
}

pub struct Module {
	state: State,
}

impl Module {
	pub fn new() -> Self {
		let state = State::new();

		// update every 15 seconds (upower refresh its data every 30 seconds)
		glib::timeout_add_seconds_local(
			15,
			clone!(
				#[strong]
				state,
				move || {
					let state = state.clone();
					glib::spawn_future_local(async move { update(&state).await });
					ControlFlow::Continue
				}
			),
		);
		// update at startup and when some events are sent
		glib::spawn_future_local(clone!(
			#[strong]
			state,
			async move {
				update(&state).await;
				if let Some(battery) = battery().await {
					let mut state_events = battery.receive_state_changed().await.fuse();
					let mut time_to_empty_events =
						battery.receive_time_to_empty_changed().await.fuse();
					let mut time_to_full_events =
						battery.receive_time_to_full_changed().await.fuse();

					// this will lead to extra (and useless) updates, but i guess
					// it should be ok
					loop {
						select! {
							_ = state_events.next() => update(&state).await,
							_ = time_to_empty_events.next() => update(&state).await,
							_ = time_to_full_events.next() => update(&state).await,
						}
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
			.bind_property("main-text", &main.battery_percentage, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("main-classes", &main.battery_percentage, "css-classes")
			.sync_create()
			.build();
		self.state
			.bind_property("time-text", &main.battery_time_to, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("time-visible", &main.battery_time_to, "visible")
			.sync_create()
			.build();
		self.state
			.bind_property("health-text", &main.battery_health, "label")
			.sync_create()
			.build();
	}

	fn remove_monitor(&self, _main: &MainWindow) {
		todo!()
	}
}

async fn battery() -> Option<&'static DeviceProxy<'static>> {
	let bus = system_bus().await?;
	match BATTERY
		.get_or_try_init(|| DeviceProxy::new(bus, BATTERY_PATH))
		.await
	{
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't get UPower battery: {e:?}");
			None
		}
	}
}

async fn update(state: &State) {
	if let Some(battery) = battery().await
		&& let Err(e) = try_update(state, battery).await
	{
		error!("Error updating battery module: {e:?}");
	}
}

async fn try_update(state: &State, battery: &DeviceProxy<'_>) -> anyhow::Result<()> {
	state.set_health_text(format!("󰣐  {:.0}%", battery.capacity().await?));

	let charge = battery.percentage().await?;
	let (icon, class, time) = match battery.state().await? {
		DeviceState::Charging => ("󰂄", "charging", Some(battery.time_to_full().await?)),
		DeviceState::Discharging => {
			#[allow(
				clippy::cast_possible_truncation,
				clippy::cast_sign_loss,
				reason = "value is between 0 and 10"
			)]
			let icon = ["󰂎", "󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"]
				[(charge / 10.).round() as usize];
			(icon, "discharging", Some(battery.time_to_empty().await?))
		}
		DeviceState::Empty => ("󰂃", "empty", None),
		DeviceState::FullyCharged => ("", "full", None),
		DeviceState::PendingCharge | DeviceState::PendingDischarge => ("", "pending", None),
		DeviceState::Unknown => ("?", "", None),
	};

	state.main_classes().clear();
	state.main_classes().push(class.into());
	let warn_level = battery.warning_level().await?;
	match warn_level {
		DeviceWarningLevel::Low => state.main_classes().push("warning".into()),
		DeviceWarningLevel::Critical => state.main_classes().push("critical".into()),
		_ => (),
	}
	// we need to send the event manually because we never call set_main_classes
	state.notify_main_classes();

	state.set_main_text(format!("{icon}  {charge:.0}%"));

	if let Some(seconds) = time
		&& seconds != 0
	{
		let minutes = seconds / 60;
		let (hours, minutes) = (minutes / 60, minutes % 60);

		if hours == 0 {
			state.set_time_text(format!("󰅐  {minutes}min"));
		} else {
			state.set_time_text(format!("󰅐  {hours}h {minutes}min"));
		}

		state.set_time_visible(true);
	} else {
		state.set_time_visible(false);
	}

	Ok(())
}
