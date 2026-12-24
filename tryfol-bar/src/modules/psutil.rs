use std::{
	cell::{Cell, RefCell},
	time::Duration,
};

use gtk4::{
	gdk::Monitor,
	glib::{self, ControlFlow, StrV, clone},
	prelude::*,
};
use log::error;
use psutil::{
	cpu::{CpuPercentCollector, cpu_freq},
	memory::{os::linux::VirtualMemoryExt as _, swap_memory, virtual_memory},
	sensors::temperatures,
};

use crate::{FormatFixed, MainWindow};

state! {
	State,
	temp_cpu: RefCell<String>,
	temp_cpu_classes: RefCell<StrV>,
	temp_disk: RefCell<String>,
	temp_disk_classes: RefCell<StrV>,
	ram_percent: RefCell<String>,
	ram_percent_classes: RefCell<StrV>,
	ram_absolute: RefCell<String>,
	cache: RefCell<String>,
	swap: RefCell<String>,
	cpu: RefCell<String>,
	cpu_classes: RefCell<StrV>,
	cpu_frequency: RefCell<String>,
	cpu_frequency_visible: Cell<bool>,
	tooltip: RefCell<String>
}

pub struct Module {
	state: State,
}

impl Module {
	pub fn new() -> Self {
		let state = State::new();

		let mut collector = match CpuPercentCollector::new() {
			Ok(x) => x,
			Err(e) => {
				error!("Couldn't create CPU percent collector: {e:?}");
				return Self { state };
			}
		};
		update(&state, &mut collector);
		glib::timeout_add_local(
			Duration::from_secs(1),
			clone!(
				#[strong]
				state,
				move || {
					update(&state, &mut collector);
					ControlFlow::Continue
				}
			),
		);

		Self { state }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		self.state
			.bind_property("temp-cpu", &main.temperatures_cpu, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("temp-cpu-classes", &main.temperatures_cpu, "css_classes")
			.sync_create()
			.build();
		self.state
			.bind_property("temp-disk", &main.temperatures_disk, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("temp-disk-classes", &main.temperatures_disk, "css_classes")
			.sync_create()
			.build();
		self.state
			.bind_property("ram-percent", &main.memory_percent, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("ram-percent-classes", &main.memory_percent, "css_classes")
			.sync_create()
			.build();
		self.state
			.bind_property("ram-absolute", &main.memory_absolute, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("cache", &main.memory_cache, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("swap", &main.memory_swap, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("cpu", &main.cpu_percent, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("cpu-classes", &main.cpu_percent, "css_classes")
			.sync_create()
			.build();
		self.state
			.bind_property("cpu-frequency", &main.cpu_frequency, "label")
			.sync_create()
			.build();
		self.state
			.bind_property("cpu-frequency-visible", &main.cpu_frequency, "visible")
			.sync_create()
			.build();
		self.state
			.bind_property("tooltip", &main.cpu, "tooltip-markup")
			.sync_create()
			.build();
	}

	fn remove_monitor(&self, _main: &MainWindow) {}
}

fn update(state: &State, collector: &mut CpuPercentCollector) {
	if let Err(e) = update_inner(state, collector) {
		error!("Cannot update psutils modules: {e:?}");
	}
}

fn update_inner(state: &State, collector: &mut CpuPercentCollector) -> psutil::Result<()> {
	// ====================== Temperatures ======================
	let temperatures = temperatures();
	let mut found = 0;
	for temperature in temperatures {
		let temperature = temperature?;
		match temperature.unit() {
			"k10temp" => {
				state.set_temp_cpu(format!("󰘚  {:.0}°C", temperature.current().celsius()));

				let mut classes = StrV::new();
				if let Some(critical) = temperature.critical()
					&& temperature.current().celsius() > critical.celsius()
				{
					classes.push("critical".into());
				} else if let Some(high) = temperature.high()
					&& temperature.current().celsius() > high.celsius()
				{
					classes.push("high".into());
				}
				state.set_temp_cpu_classes(classes);
				found |= 0b01;
			}
			"nvme" => {
				state.set_temp_disk(format!("󰋊  {:.0}°C", temperature.current().celsius()));

				let mut classes = StrV::new();
				classes.push("right".into());
				if let Some(critical) = temperature.critical()
					&& temperature.current().celsius() > critical.celsius()
				{
					classes.push("critical".into());
				} else if let Some(high) = temperature.high()
					&& temperature.current().celsius() > high.celsius()
				{
					classes.push("high".into());
				}
				state.set_temp_disk_classes(classes);
				found |= 0b10;
			}
			_ => (),
		}

		// if we don't stop early we get errors for some reason
		if found & 0b11 == 0b11 {
			break;
		}
	}

	// ====================== Memory ======================
	let vmem = virtual_memory()?;
	let swap_mem = swap_memory()?;

	let cache = vmem.buffers() + vmem.cached();
	let absolute = (vmem.total() - vmem.free()) - cache;
	let percent = absolute * 100 / vmem.total();
	let swap = swap_mem.used();

	state.set_ram_percent(format!("{percent}%"));
	state.set_ram_absolute(format_bytes(absolute));
	state.set_cache(format!("  {}", format_bytes(cache)));
	state.set_swap(format!("󰋊  {}", format_bytes(swap)));

	if percent > 90 {
		state.set_ram_percent_classes(StrV::from(["critical"]));
	} else if percent > 70 {
		state.set_ram_percent_classes(StrV::from(["warning"]));
	} else {
		state.set_ram_percent_classes(StrV::new());
	}

	// ====================== CPU ======================
	let percentage = collector.cpu_percent()?;
	let percpu_percents = collector.cpu_percent_percpu()?;

	state.set_cpu(format!("󰻠  {percentage:.0}%"));
	if percentage > 90. {
		state.set_cpu_classes(StrV::from(["critical"]));
	} else if percentage > 70. || percpu_percents.iter().any(|p| *p >= 95.0) {
		state.set_cpu_classes(StrV::from(["warning"]));
	} else {
		state.set_cpu_classes(StrV::new());
	}

	if let Some(frequency) = cpu_freq()? {
		state.set_cpu_frequency_visible(true);
		state.set_cpu_frequency(format!(" @ {:.2}GHz", frequency.current() / 1000.));
	} else {
		state.set_cpu_frequency_visible(false);
	}

	state.set_tooltip(
		percpu_percents
			.into_iter()
			.enumerate()
			.map(|(i, percent)| format!("Cpu <tt>{i:2}</tt>: <tt>{percent:3.0}</tt>%"))
			.collect::<Vec<_>>()
			.join("\n"),
	);

	Ok(())
}

fn format_bytes(quantity: u64) -> String {
	const UNIT_MULTIPLIER: f64 = 1024.;
	const UNIT_PREFIXES: &[&str] = &["", "k", "M", "G", "T", "P", "E"];

	#[expect(
		clippy::cast_precision_loss,
		reason = "the maximum exact value a f64 can hold is 8192 TB. I doubt I'll ever have this much RAM"
	)]
	let mut quantity = quantity as f64;
	let mut i = 0;
	#[expect(
		clippy::while_float,
		reason = "this will only infinitely loop if `quantity` is infinite"
	)]
	while quantity > 1000. {
		quantity /= UNIT_MULTIPLIER;
		i += 1;
	}

	format!("{}{}B", quantity.format_fixed(3), UNIT_PREFIXES[i])
}
