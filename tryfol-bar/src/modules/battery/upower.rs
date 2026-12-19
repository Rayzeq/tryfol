#![expect(
	dead_code,
	reason = "this is a generic UPower proxy, I'm not using everything available"
)]

use std::collections::HashMap;

use zbus::{OwnedVariant, Result, proxy};

pub mod device {
	use serde::Deserialize;
	use serde_repr::Deserialize_repr;

	#[derive(Deserialize_repr, zbus::Type)]
	#[repr(u32)]
	pub enum Type {
		Unknown = 0,
		LinePower = 1,
		Battery = 2,
		Ups = 3,
		Monitor = 4,
		Mouse = 5,
		Keyboard = 6,
		Pda = 7,
		Phone = 8,
		MediaPlayer = 9,
		Tablet = 10,
		Computer = 11,
		GamingInput = 12,
		Pen = 13,
		Touchpad = 14,
		Modem = 15,
		Network = 16,
		Headset = 17,
		Speakers = 18,
		Headphones = 19,
		Video = 20,
		OtherAudio = 21,
		RemoteControl = 22,
		Printer = 23,
		Scanner = 24,
		Camera = 25,
		Wearable = 26,
		Toy = 27,
		BluetoothGeneric = 28,
	}

	#[derive(Deserialize_repr, zbus::Type)]
	#[repr(u32)]
	pub enum State {
		Unknown = 0,
		Charging = 1,
		Discharging = 2,
		Empty = 3,
		FullyCharged = 4,
		PendingCharge = 5,
		PendingDischarge = 6,
	}

	#[derive(Deserialize_repr, zbus::Type)]
	#[repr(u32)]
	pub enum Technology {
		Unknown = 0,
		LithiumIon = 1,
		LithiumPolymer = 2,
		LithiumIronPhosphate = 3,
		LeadAcid = 4,
		NickelCadmium = 5,
		NickelMetalHydride = 6,
	}

	#[derive(Deserialize_repr, zbus::Type)]
	#[repr(u32)]
	pub enum WarningLevel {
		Unknown = 0,
		None = 1,
		/// Only for UPSes
		Discharging = 2,
		Low = 3,
		Critical = 4,
		Action = 5,
	}

	#[derive(Deserialize_repr, zbus::Type)]
	#[repr(u32)]
	pub enum BatteryLevel {
		Unknown = 0,
		/// The battery does not use a coarse level of battery reporting
		None = 1,
		Low = 3,
		Critical = 4,
		Normal = 6,
		High = 7,
		Full = 8,
	}

	#[derive(Deserialize, zbus::Type)]
	#[zbus(signature = "s")]
	pub enum CapacityLevel {
		Unknown,
		Critical,
		Low,
		Normal,
		High,
		Full,
	}
}

#[proxy(
	interface = "org.freedesktop.UPower.Device",
	default_service = "org.freedesktop.UPower"
)]
pub trait Device {
	/// Refreshes the data collected from the power source.
	fn refresh(&self) -> Result<()>;

	/// Gets history for the power device that is persistent across reboots.
	fn get_history(
		&self,
		r#type: &str,
		timespan: u32,
		resolution: u32,
	) -> Result<Vec<(u32, f64, u32)>>;

	/// Gets statistics for the power device that may be interesting to show on a graph in the session.
	fn get_statistics(&self, r#type: &str) -> Result<Vec<(f64, f64)>>;

	/// Limiting the battery charge to the configured thresholds [`Self::charge_start_threshold`] and [`Self::charge_end_threshold`].
	fn enable_charge_threshold(&self, charge_threshold: bool) -> Result<()>;

	/// OS specific native path of the power source.
	///
	/// On Linux this is the sysfs path, for example `/sys/devices/LNXSYSTM:00/device:00/PNP0C0A:00/power_supply/BAT0`. Is blank if the device is being driven by a user space driver.
	#[zbus(property)]
	fn native_path(&self) -> Result<String>;

	/// Name of the vendor of the battery.
	#[zbus(property)]
	fn vendor(&self) -> Result<String>;

	/// Name of the model of this battery.
	#[zbus(property)]
	fn model(&self) -> Result<String>;

	/// Unique serial number of the battery.
	#[zbus(property)]
	fn serial(&self) -> Result<String>;

	/// The point in time (seconds since the Epoch Jan 1, 1970 0:00 UTC) that data was read from the power source.
	#[zbus(property)]
	fn update_time(&self) -> Result<u64>;

	/// Type of power source.
	///
	/// If the value is set to "Battery", you will need to verify that the property [`Self::power_supply()`] has the value `true` before considering it as a laptop battery. Otherwise it will likely be the battery for a device of an unknown type.
	#[zbus(property)]
	fn r#type(&self) -> Result<device::Type>;

	/// If the power device is used to supply the system. This would be set `true` for laptop batteries and UPS devices, but set `false` for wireless mice or PDAs.
	#[zbus(property)]
	fn power_supply(&self) -> Result<bool>;

	/// If the power device has history.
	#[zbus(property)]
	fn has_history(&self) -> Result<bool>;

	/// If the power device has statistics.
	#[zbus(property)]
	fn has_statistics(&self) -> Result<bool>;

	/// Whether power is currently being provided through line power.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::LinePower`].
	#[zbus(property)]
	fn online(&self) -> Result<bool>;

	/// Amount of energy (measured in Wh) currently available in the power source.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn energy(&self) -> Result<f64>;

	/// Amount of energy (measured in Wh) in the power source when it's considered to be empty.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn energy_empty(&self) -> Result<f64>;

	/// Amount of energy (measured in Wh) in the power source when it's considered full.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn energy_full(&self) -> Result<f64>;

	/// Amount of energy (measured in Wh) the power source is designed to hold when it's considered full.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn energy_full_design(&self) -> Result<f64>;

	/// Amount of energy being drained from the source, measured in W. If positive, the source is being discharged, if negative it's being charged.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn energy_rate(&self) -> Result<f64>;

	/// Voltage in the Cell or being recorded by the meter.
	#[zbus(property)]
	fn voltage(&self) -> Result<f64>;

	/// The number of charge cycles as defined by the TCO certification, or -1 if that value is unknown or not applicable.
	#[zbus(property)]
	fn charge_cycles(&self) -> Result<i32>;

	/// Luminosity being recorded by the meter.
	#[deprecated(
		since = "0.1.0",
		note = "This property is deprecated since the code it depends on was removed in 0.99.12"
	)]
	#[zbus(property)]
	fn luminosity(&self) -> Result<f64>;

	/// Number of seconds until the power source is considered empty. Is set to 0 if unknown.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn time_to_empty(&self) -> Result<i64>;

	/// Number of seconds until the power source is considered full. Is set to 0 if unknown.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn time_to_full(&self) -> Result<i64>;

	/// The amount of energy left in the power source expressed as a percentage between 0 and 100.
	///
	/// Typically this is the same as `(energy - energy-empty) / (energy-full - energy-empty)`. However, some primitive power sources are capable of only reporting percentages and in this case the energy-* properties will be unset while this property is set.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	///
	/// The percentage will be an approximation if the `battery level` is set to something other than None. The percentage is kept for compatibility reasons.
	#[zbus(property)]
	fn percentage(&self) -> Result<f64>;

	/// The temperature of the device in degrees Celsius.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn temperature(&self) -> Result<f64>;

	/// If the power source is present in the bay.
	///
	/// This field is required as some batteries are hot-removable, for example expensive UPS and most laptop batteries.
	///  
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn is_present(&self) -> Result<bool>;

	/// State property
	#[zbus(property)]
	fn state(&self) -> Result<device::State>;

	/// If the power source is rechargeable.
	///  
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn is_rechargeable(&self) -> Result<bool>;

	/// The capacity of the power source expressed as a percentage between 0 and 100.
	///
	/// The capacity of the battery will reduce with age. A capacity value less than 75% is usually a sign that you should renew your battery.
	/// Typically this value is the same as `(full-design / full) * 100`. However, some primitive power sources are not capable reporting capacity and in this case the capacity property will be unset.
	///
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn capacity(&self) -> Result<f64>;

	/// Technology used in the battery.
	///  
	/// This property is only valid if the property [`Self::r#type()`] has the value [`DeviceType::Battery`].
	#[zbus(property)]
	fn technology(&self) -> Result<device::Technology>;

	/// Warning level of the battery.
	#[zbus(property)]
	fn warning_level(&self) -> Result<device::WarningLevel>;

	/// The level of the battery for devices which do not report a percentage but rather a coarse battery level.
	///
	/// If the value is [`DeviceBatteryLevel::None`], then the device does not support coarse battery reporting, and the percentage should be used instead.
	#[zbus(property)]
	fn battery_level(&self) -> Result<device::BatteryLevel>;

	/// An icon name, following the Icon Naming Specification.
	///
	/// Note that the icons might not match end-user expectations in terms of presentation relative to the amount of battery left or perceived to be left.
	/// It is recommended that front-ends use the [`Self::battery_level()`] property first, if available, followed by the [`Self::percentage()`], to present a more realistic battery level to the user.
	#[zbus(property)]
	fn icon_name(&self) -> Result<String>;

	/// When a start charge threshold is set the battery won't get charged until the charge drops under this threshold.
	///
	/// In general case, this value is between 0 and 100. If it is [`u32::MAX`], upower will skip to set charge_control_start_threshold.
	#[zbus(property)]
	fn charge_start_threshold(&self) -> Result<u32>;

	/// The end charge threshold stops the battery from getting charged after the set threshold.
	///
	/// In general case, this value is between 0 and 100. If it is [`u32::MAX`], upower will skip to set charge_control_end_threshold.
	#[zbus(property)]
	fn charge_end_threshold(&self) -> Result<u32>;

	/// If battery charge start and end limits are applied.
	#[zbus(property)]
	fn charge_threshold_enabled(&self) -> Result<bool>;

	/// If setting battery charge limits is supported.
	#[zbus(property)]
	fn charge_threshold_supported(&self) -> Result<bool>;

	/// The types of settings for charge thresholds that are supported.
	///
	/// The value is a bitmask value and it is the sum of the supported types.
	///
	/// - **1**: the system supports charge start threshold. The battery discharges to a percentage, then starts charging.
	/// - **2**: the system supports charge end threshold. The battery charges to a percentage, then stops charging.
	/// - **4**: the system supports optimized charging behaviors controlled by the system firmware.
	///
	/// # Examples
	///
	/// If the system supports charge start threshold and charge end threshold, the value is 3. If the system supports charge end threshold and the battery charging behavior is controlled by the system firmware, the value is 6.
	#[zbus(property)]
	fn charge_threshold_settings_supported(&self) -> Result<u32>;

	/// The minimum design voltage of the battery, as reported by the kernel.
	#[zbus(property)]
	fn voltage_min_design(&self) -> Result<f64>;

	/// The maximum design voltage of the battery, as reported by the kernel.
	#[zbus(property)]
	fn voltage_max_design(&self) -> Result<f64>;

	/// Coarse representation of battery capacity.
	#[deprecated(
		since = "0.1.0",
		note = "This property is deprecated since it is duplicated from the [`Self::battery_level()`] property."
	)]
	#[zbus(property)]
	fn capacity_level(&self) -> Result<String>;
}

pub mod power_profiles {
	use serde::Deserialize;

	#[derive(Deserialize, zbus::Type)]
	#[zbus(signature = "s")]
	#[serde(rename_all = "kebab-case")]
	pub enum PerformanceDegradationReason {
		/// Performance is not degraded.
		#[serde(rename = "")]
		None,
		/// The computer is sitting on the user's lap.
		LapDetected,
		/// The computer is close to overheating.
		HighOperatingTemperature,
		#[serde(other)]
		Unknown,
	}
}

#[proxy(
	interface = "org.freedesktop.UPower.PowerProfiles",
	default_service = "org.freedesktop.UPower.PowerProfiles",
	default_path = "/org/freedesktop/UPower/PowerProfiles"
)]
pub trait PowerProfiles {
	/// This forces the passed profile (either 'power-saver' or 'performance') to be activated until either the caller quits, [`Self::release_profile`] is called, or the [`Self::active_profile`] is changed by the user.
	///
	/// This should be used programmatically by OS components when, eg. high- performance workloads are started with the "performance" profile, or battery will soon be critically low with the "power-saver" profile.
	///
	/// When conflicting profiles are requested to be held, the 'power-saver' profile will be activated in preference to the 'performance' profile.
	///
	/// Those holds will be automatically cancelled if the user manually switches to another profile, and the [`Self::profile_released`] signal will be emitted.
	fn hold_profile(&self, profile: &str, reason: &str, application_id: &str) -> Result<u32>;

	/// This removes the hold that was set on a profile.
	fn release_profile(&self, cookie: u32) -> Result<()>;

	/// This signal will be emitted if the profile is released because the [`Self::active_profile`] was manually changed.
	///
	/// The signal will only be emitted to the process that originally called [`Self::hold_profile`].
	#[zbus(signal)]
	fn profile_released(&self, cookie: u32) -> Result<()>;

	/// The type of the currently active profile.
	///
	/// It might change automatically if a profile is held, using the [`Self::hold_profile`] function.
	#[zbus(property)]
	fn active_profile(&self) -> Result<String>;
	#[zbus(property)]
	fn set_active_profile(&self, value: &str) -> Result<()>;

	#[deprecated(
		since = "0.1.0",
		note = "This property is deprecated, and unused since version 0.9."
	)]
	#[zbus(property)]
	fn performance_inhibited(&self) -> Result<String>;

	/// This will be set if the performance power profile is running in degraded mode, with the value being used to identify the reason for that degradation.
	#[zbus(property)]
	fn performance_degraded(&self) -> Result<power_profiles::PerformanceDegradationReason>;

	/// An array of key-pair values representing each profile.
	///
	/// The key named `Driver` identifies the power-profiles-daemon backend code used to implement the profile.
	///
	/// The key named `Profile` will be one of:
	/// - `power-saver` (battery saving profile)
	/// - `balanced` (the default profile)
	/// - `performance` (a profile that does not care about noise or battery consumption)
	///
	/// Only one of each type of profile will be listed, with the daemon choosing the more appropriate "driver" for each profile type.
	///
	/// This list is guaranteed to be sorted in the same order that the profiles are listed above.
	#[zbus(property)]
	fn profiles(&self) -> Result<Vec<HashMap<String, OwnedVariant>>>;

	/// An array of strings listing each one of the "actions" implemented in the running daemon.
	///
	/// This is used by API users to figure out whether particular functionality is available in a version of the daemon.
	#[zbus(property)]
	fn actions(&self) -> Result<Vec<String>>;

	/// A list of dictionaries representing the current profile holds.
	///
	/// The keys in the dict are `ApplicationId`, `Profile` and `Reason`, and correspond to the `application_id`, `profile` and `reason` arguments passed to [`Self::hold_profile`].
	#[zbus(property)]
	fn active_profile_holds(&self) -> Result<Vec<HashMap<String, OwnedVariant>>>;

	/// The version of the power-profiles-daemon software.
	#[zbus(property)]
	fn version(&self) -> Result<String>;
}
