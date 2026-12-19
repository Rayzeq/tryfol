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
	modules::{
		battery::upower::{PowerProfilesProxy, power_profiles::PerformanceDegradationReason},
		system_bus,
	},
};

mod upower;

use upower::{
	DeviceProxy,
	device::{State as UPowerState, WarningLevel},
};

static BATTERY: OnceCell<DeviceProxy> = OnceCell::const_new();
static POWER_PROFILES: OnceCell<PowerProfilesProxy> = OnceCell::const_new();

state! {
	State,
	warn_visible: Cell<bool>,
	warn_tooltip: RefCell<String>,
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
				update_warn(&state).await;
				if let Some(battery) = battery().await
					&& let Some(power_profiles) = power_profiles().await
				{
					let mut state_events = battery.receive_state_changed().await.fuse();
					let mut time_to_empty_events =
						battery.receive_time_to_empty_changed().await.fuse();
					let mut time_to_full_events =
						battery.receive_time_to_full_changed().await.fuse();
					let mut performance_degraded_events = power_profiles
						.receive_performance_degraded_changed()
						.await
						.fuse();

					// this will lead to extra (and useless) updates, but i guess
					// it should be ok
					loop {
						select! {
							_ = state_events.next() => update(&state).await,
							_ = time_to_empty_events.next() => update(&state).await,
							_ = time_to_full_events.next() => update(&state).await,
							_ = performance_degraded_events.next() => update_warn(&state).await,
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
			.bind_property("warn-visible", &main.power_warning, "visible")
			.sync_create()
			.build();
		self.state
			.bind_property("warn-tooltip", &main.power_warning, "tooltip-text")
			.sync_create()
			.build();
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
		.get_or_try_init(|| DeviceProxy::new(bus, "/org/freedesktop/UPower/devices/battery_BAT0"))
		.await
	{
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't get UPower battery: {e:?}");
			None
		}
	}
}

async fn power_profiles() -> Option<&'static PowerProfilesProxy<'static>> {
	let bus = system_bus().await?;
	match POWER_PROFILES
		.get_or_try_init(|| PowerProfilesProxy::new(bus))
		.await
	{
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't get UPower profiles: {e:?}");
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
		UPowerState::Charging => ("󰂄", "charging", Some(battery.time_to_full().await?)),
		UPowerState::Discharging => {
			#[allow(
				clippy::cast_possible_truncation,
				clippy::cast_sign_loss,
				reason = "value is between 0 and 10"
			)]
			let icon = ["󰂎", "󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"]
				[(charge / 10.).round() as usize];
			(icon, "discharging", Some(battery.time_to_empty().await?))
		}
		UPowerState::Empty => ("󰂃", "empty", None),
		UPowerState::FullyCharged => ("", "full", None),
		UPowerState::PendingCharge | UPowerState::PendingDischarge => ("", "pending", None),
		UPowerState::Unknown => ("?", "", None),
	};

	let mut classes = StrV::new();
	classes.push(class.into());
	let warn_level = battery.warning_level().await?;
	match warn_level {
		WarningLevel::Low => classes.push("warning".into()),
		WarningLevel::Critical => classes.push("critical".into()),
		_ => (),
	}
	state.set_main_classes(classes);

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

async fn update_warn(state: &State) {
	let Some(power_profiles) = power_profiles().await else {
		return;
	};

	let text = match power_profiles.performance_degraded().await {
		Ok(PerformanceDegradationReason::None) => {
			state.set_warn_visible(false);
			return;
		}
		Ok(PerformanceDegradationReason::LapDetected) => "Lap detected",
		Ok(PerformanceDegradationReason::HighOperatingTemperature) => "High temperature",
		Ok(PerformanceDegradationReason::Unknown) => "Unknown (fix code !)",
		Err(e) => {
			error!("Error while getting performance degradation reason: {e:?}");
			return;
		}
	};
	state.set_warn_visible(true);
	state.set_warn_tooltip(text);
}
