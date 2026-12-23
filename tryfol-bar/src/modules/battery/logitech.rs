use std::{cell::RefCell, rc::Rc, time::Duration};

use futures::StreamExt;
use gtk4::{Label, glib::StrV, prelude::*};
use log::error;
use openlogi_core::device::{
	BatteryInfo, BatteryLevel, BatteryStatus, DeviceKind, prettify_codename,
};
use openlogi_hid::{Enumerator, host::backend, inventory::events::event_channel, watch_hotplug};

use super::{LogitechState, battery_level_icon};

pub type Id = (String, u8);

state! {
	Device,
	text: RefCell<String>,
	tooltip: RefCell<String>,
	classes: RefCell<StrV>
}

pub fn widget_for_device(device: &Device) -> Label {
	let label = Label::default();
	device
		.bind_property("text", &label, "label")
		.sync_create()
		.build();
	device
		.bind_property("tooltip", &label, "tooltip_text")
		.sync_create()
		.build();
	device
		.bind_property("classes", &label, "css_classes")
		.sync_create()
		.build();
	label
}

pub async fn watch(state: Rc<RefCell<LogitechState>>) {
	let (notifier, mut events) = event_channel();
	let mut enumerator = Enumerator::with_backend(backend()).with_event_notifier(notifier);
	let mut hotplug = match watch_hotplug() {
		Ok(x) => x,
		Err(e) => {
			error!("Couldn't watch HID hotplug: {e:?}");
			return;
		}
	};

	loop {
		match enumerator.enumerate().await {
			Ok(inventories) => {
				let mut state = state.borrow_mut();
				let mut ids = Vec::new();
				for inventory in inventories {
					let Some(receiver_id) = inventory.receiver.unique_id else {
						continue;
					};
					for device in inventory.paired {
						if !device.online {
							continue;
						}
						let Some(battery) = device.battery else {
							continue;
						};
						ids.push((receiver_id.clone(), device.slot));

						let state_device = if let Some(device) =
							state.devices.get(&(receiver_id.clone(), device.slot))
						{
							device
						} else {
							state
								.devices
								.insert((receiver_id.clone(), device.slot), Device::new());
							let state_device =
								state.devices[&(receiver_id.clone(), device.slot)].clone();
							for (container, labels) in &mut state.monitors {
								let label = widget_for_device(&state_device);
								container.append(&label);
								labels.insert((receiver_id.clone(), device.slot), label);
							}
							&state.devices[&(receiver_id.clone(), device.slot)]
						};

						update_device(
							state_device,
							device
								.codename
								.as_deref()
								.map(prettify_codename)
								.as_ref()
								.unwrap_or(&inventory.receiver.name),
							device.kind,
							&battery,
						);
					}
				}

				state.devices.retain(|id, _| ids.contains(id));
				for (container, labels) in &mut state.monitors {
					labels.retain(|id, label| {
						let keep = ids.contains(id);
						if !keep {
							container.remove(label);
						}
						keep
					});
				}
			}
			Err(e) => error!("Couldn't list Logitech devices: {e:?}"),
		}

		let retry = enumerator.retry_needed_last_tick();
		tokio::select! {
			() = tokio::time::sleep(Duration::from_secs(2)), if retry => (),
			Some(_) = events.recv() => (),
			Some(_) = hotplug.next() => (),
		}
	}
}

pub fn update_device(device: &Device, name: &str, kind: DeviceKind, battery: &BatteryInfo) {
	let charge = battery.percentage.map(f64::from).or(match battery.level {
		BatteryLevel::Critical => Some(5.),
		BatteryLevel::Low => Some(20.),
		BatteryLevel::Good => Some(60.),
		BatteryLevel::Full => Some(100.),
		BatteryLevel::Unknown => None,
	});
	let (icon, class) = match battery.status {
		BatteryStatus::Charging | BatteryStatus::ChargingSlow => ("󰂄", "charging"),
		BatteryStatus::Discharging => (charge.map_or("?", battery_level_icon), "discharging"),
		BatteryStatus::Full => ("", "full"),
		BatteryStatus::Error => ("󰂃", "error"),
		BatteryStatus::Unknown => ("󰂑", "unknown"),
	};
	let device_icon = match kind {
		DeviceKind::Mouse => "󰍽",
		DeviceKind::Keyboard => "󰌌",
		DeviceKind::Headset => "󰋎",
		DeviceKind::Gamepad => "󰊴",
		_ => "?",
	};

	let slow_icon = if matches!(battery.status, BatteryStatus::ChargingSlow) {
		"󱙷 "
	} else {
		""
	};
	let text = battery.percentage.map_or_else(
		|| format!("{device_icon} {slow_icon}{icon}"),
		|percentage| format!("{device_icon} {slow_icon}{icon}  {percentage}%"),
	);
	device.set_text(text);
	device.set_tooltip(name);

	let mut classes = StrV::new();
	classes.push(class.into());
	classes.push("right".into());
	if battery.needs_attention() {
		classes.push(
			if battery.level == BatteryLevel::Critical {
				"critical"
			} else {
				"warning"
			}
			.into(),
		);
	}
	device.set_classes(classes);
}
