use std::{rc::Rc, time::Duration};

use gtk4::{
	Label, Widget,
	gdk::Monitor,
	glib::{self, ControlFlow, clone},
	prelude::*,
};
use log::error;
use psutil::{
	cpu::{CpuPercentCollector, cpu_freq},
	memory::{os::linux::VirtualMemoryExt as _, swap_memory, virtual_memory},
	sensors::temperatures,
};

use crate::{
	FormatFixed, MainWindow,
	state::{Classes, Prop},
};

struct State {
	temp_cpu: Prop<Label, str>,
	temp_cpu_classes: Classes,
	temp_disk: Prop<Label, str>,
	temp_disk_classes: Classes,
	ram_percent: Prop<Label, str>,
	ram_percent_classes: Classes,
	ram_absolute: Prop<Label, str>,
	cache: Prop<Label, str>,
	swap: Prop<Label, str>,
	cpu: Prop<Label, str>,
	cpu_classes: Classes,
	cpu_frequency: Prop<Label, str>,
	cpu_frequency_visible: Prop<Widget, bool>,
	tooltip: Prop<Widget, str>,
}

pub struct Module {
	state: Rc<State>,
}

impl Module {
	pub fn new() -> Self {
		let state = Rc::new(State {
			temp_cpu: Prop::default(),
			temp_cpu_classes: Classes::default(),
			temp_disk: Prop::default(),
			temp_disk_classes: Classes::default(),
			ram_percent: Prop::default(),
			ram_percent_classes: Classes::default(),
			ram_absolute: Prop::default(),
			cache: Prop::default(),
			swap: Prop::default(),
			cpu: Prop::default(),
			cpu_classes: Classes::default(),
			cpu_frequency: Prop::default(),
			cpu_frequency_visible: Prop::new(|w, visible| w.set_visible(*visible)),
			tooltip: Prop::new(|w, markup| w.set_tooltip_markup(Some(markup))),
		});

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
		self.state.temp_cpu.add(&main.temperatures_cpu);
		self.state
			.temp_cpu_classes
			.add_widget(&main.temperatures_cpu);
		self.state.temp_disk.add(&main.temperatures_disk);
		self.state
			.temp_disk_classes
			.add_widget(&main.temperatures_disk);
		self.state.ram_percent.add(&main.memory_percent);
		self.state
			.ram_percent_classes
			.add_widget(&main.memory_percent);
		self.state.ram_absolute.add(&main.memory_absolute);
		self.state.cache.add(&main.memory_cache);
		self.state.swap.add(&main.memory_swap);
		self.state.cpu.add(&main.cpu_percent);
		self.state.cpu_classes.add_widget(&main.cpu_percent);
		self.state.cpu_frequency.add(&main.cpu_frequency);
		self.state.cpu_frequency_visible.add(&main.cpu_frequency);
		self.state.tooltip.add(&main.cpu);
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
				state
					.temp_cpu
					.set(format!("󰘚  {:.0}°C", temperature.current().celsius()));

				if let Some(critical) = temperature.critical()
					&& temperature.current().celsius() > critical.celsius()
				{
					state.temp_cpu_classes.set(["critical"]);
				} else if let Some(high) = temperature.high()
					&& temperature.current().celsius() > high.celsius()
				{
					state.temp_cpu_classes.set(["high"]);
				} else {
					state.temp_disk_classes.set([]);
				}
				found |= 0b01;
			}
			"nvme" => {
				state
					.temp_disk
					.set(format!("󰋊  {:.0}°C", temperature.current().celsius()));

				if let Some(critical) = temperature.critical()
					&& temperature.current().celsius() > critical.celsius()
				{
					state.temp_disk_classes.set(["critical"]);
				} else if let Some(high) = temperature.high()
					&& temperature.current().celsius() > high.celsius()
				{
					state.temp_disk_classes.set(["high"]);
				} else {
					state.temp_disk_classes.set([]);
				}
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

	state.ram_percent.set(format!("{percent}%"));
	state.ram_absolute.set(format_bytes(absolute));
	state.cache.set(format!("  {}", format_bytes(cache)));
	state.swap.set(format!("󰋊  {}", format_bytes(swap)));

	if percent > 90 {
		state.ram_percent_classes.set(["critical"]);
	} else if percent > 70 {
		state.ram_percent_classes.set(["warning"]);
	} else {
		state.ram_percent_classes.set([]);
	}

	// ====================== CPU ======================
	let percentage = collector.cpu_percent()?;
	let percpu_percents = collector.cpu_percent_percpu()?;

	state.cpu.set(format!("󰻠  {percentage:.0}%"));
	if percentage > 90. {
		state.cpu_classes.set(["critical"]);
	} else if percentage > 70. || percpu_percents.iter().any(|p| *p >= 95.0) {
		state.cpu_classes.set(["warning"]);
	} else {
		state.cpu_classes.set([]);
	}

	if let Some(frequency) = cpu_freq()? {
		state.cpu_frequency_visible.set(true);
		state
			.cpu_frequency
			.set(format!(" @ {:.2}GHz", frequency.current() / 1000.));
	} else {
		state.cpu_frequency_visible.set(false);
	}

	state.tooltip.set(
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
