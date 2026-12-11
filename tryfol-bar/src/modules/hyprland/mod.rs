use std::{
	cell::{Cell, RefCell},
	collections::{HashMap, HashSet},
	rc::Rc,
	sync::LazyLock,
};

use anyhow::Context;
use futures::StreamExt;
use gtk4::{
	Box, Label, gdk,
	glib::{self, clone},
	prelude::*,
};
use hyprland::{
	data::{Client, Workspaces},
	dispatch::{Dispatch, DispatchType},
	event_listener::{
		Event, EventStream, WindowEventData, WorkspaceEventData, WorkspaceMovedEventData,
	},
	shared::{HyprData, HyprDataActiveOptional, HyprDataVec, WorkspaceAddress, WorkspaceId},
};
use log::error;
use regex::Regex;

use crate::{HasTooltip, MainWindow};

mod constellation;
use constellation::Constellation;

const ACTIVE_WORKSPACE_CLASS: &str = "active";
const AUTOKILL: &[&str] = &["Update - Sublime Text", "Update - Sublime Merge"];

#[expect(
	clippy::unwrap_used,
	reason = "regex creation only panics if the pattern is invalid"
)]
static REWRITES: LazyLock<[(Regex, &'static str); 6]> = LazyLock::new(|| {
	[
		// this will apply to youtube inside firefox
		(
			Regex::new(r"(.*) - YouTube").unwrap(),
			"<span foreground=\"#ff0000\">󰗃</span>  $1",
		),
		(
			Regex::new(r"(.*) — Mozilla Firefox Private Browsing$").unwrap(),
			"<span foreground=\"#b13dff\">󰈹</span>  $1",
		),
		(Regex::new(r"(.*) — Mozilla Firefox$").unwrap(), "󰈹  $1"),
		(Regex::new(r"(.*) - Sublime Text \(.*\)$").unwrap(), "  $1"),
		(Regex::new(r"(.*) - Discord$").unwrap(), "󰙯  $1"),
		// remove space between icons
		(Regex::new(r"([>󰀁-󱫰-])  ([<󰀁-󱫰-])").unwrap(), "$1 $2"),
	]
});

#[derive(Default)]
struct Monitor {
	container: Option<Box>,
	workspaces: HashMap<WorkspaceId, Constellation>,
}

pub struct Module {
	monitors: Rc<RefCell<HashMap<String, Monitor>>>,
	windows: Rc<RefCell<(Option<String>, Vec<Label>)>>,
}

impl Module {
	pub fn new() -> Self {
		let monitors: Rc<RefCell<HashMap<String, Monitor>>> = Rc::default();
		let windows: Rc<RefCell<(Option<String>, Vec<Label>)>> = Rc::default();
		glib::spawn_future_local(clone!(
			#[strong]
			monitors,
			#[strong]
			windows,
			async move {
				if let Err(e) = run(monitors, windows).await {
					error!("Error in Hyprland module: {e:?}");
				} else {
					error!("Hyprland events stopped");
				}
			}
		));

		Self { monitors, windows }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, monitor: &gdk::Monitor, main: &MainWindow) {
		let mut windows = self.windows.borrow_mut();
		update_window(&main.window, windows.0.as_deref());
		windows.1.push(main.window.clone());

		let finish_init =
			|name, container: &Box, monitors: &Rc<RefCell<HashMap<String, Monitor>>>| {
				let mut monitors = monitors.borrow_mut();
				let monitor = monitors.entry(String::from(name)).or_default();

				monitor.set_container(Some(container.clone()));
			};

		if let Some(name) = monitor.connector() {
			finish_init(name, &main.workspaces, &self.monitors);
		} else {
			let signal_id = Rc::new(Cell::new(None));
			let id = monitor.connect_connector_notify(clone!(
				#[weak(rename_to = container)]
				main.workspaces,
				#[weak(rename_to = monitors)]
				self.monitors,
				#[strong]
				signal_id,
				move |monitor| {
					if let Some(name) = monitor.connector() {
						finish_init(name, &container, &monitors);
						if let Some(id) = signal_id.take() {
							monitor.disconnect(id);
						}
					}
				}
			));
			signal_id.set(Some(id));
		}
	}

	fn remove_monitor(&self, main: &MainWindow) {
		let mut windows = self.windows.borrow_mut();
		if let Some(index) = windows.1.iter().position(|x| *x == main.window) {
			windows.1.swap_remove(index);
		}

		if let Some(monitor) = self
			.monitors
			.borrow_mut()
			.values_mut()
			.find(|m| matches!(&m.container, Some(monitor) if *monitor == main.workspaces))
		{
			monitor.set_container(None);
		}
	}
}

impl Monitor {
	fn set_container(&mut self, container: Option<Box>) {
		if let Some(old_container) = self.container.take() {
			for button in self.workspaces.values() {
				old_container.remove(button);
			}
		}

		if let Some(new_container) = &container {
			let mut workspaces: Vec<_> = self.workspaces.iter().collect();
			workspaces.sort_by_key(|(id, _)| **id);
			for (_, button) in workspaces {
				new_container.append(button);
			}
		}
		self.container = container;
	}

	fn insert_workspace(&mut self, id: WorkspaceId, button: Constellation) {
		if let Some(container) = &self.container {
			let previous = self
				.workspaces
				.iter()
				.filter(|(i, _)| **i < id)
				.max_by_key(|(id, _)| **id)
				.map(|(_, workspace)| workspace);
			container.insert_child_after(&button, previous);
		}
		self.workspaces.insert(id, button);
	}
}

async fn run(
	monitors: Rc<RefCell<HashMap<String, Monitor>>>,
	windows: Rc<RefCell<(Option<String>, Vec<Label>)>>,
) -> anyhow::Result<()> {
	let mut events = EventStream::new();

	// fetch data after starting to listen to events to not miss anything
	if let Some(client) = Client::get_active_async().await? {
		let current_window = format_window(&WindowEventData {
			class: client.class,
			title: client.title,
			address: client.address,
		});
		let mut windows = windows.borrow_mut();
		for window in &windows.1 {
			update_window(window, Some(&current_window));
		}
		windows.0 = Some(current_window);
	}
	sync_monitors(&monitors).await?;

	while let Some(event) = events.next().await.transpose()? {
		match event {
			Event::WorkspaceAdded(WorkspaceEventData {
				name: _,
				// just check that it's a regular workspace, we need to fetch everything
				// because we don't know on which monitor the workspace was added
				id: WorkspaceAddress::Regular(_),
			}) => sync_monitors(&monitors).await?,
			Event::WorkspaceDeleted(WorkspaceEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
			}) => clean_monitors(&mut monitors.borrow_mut(), |i, _| i == id),
			Event::WorkspaceChanged(WorkspaceEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
			}) => {
				let monitors = monitors.borrow();
				let monitor = monitors.values().find(|m| m.workspaces.contains_key(&id));
				if let Some(monitor) = monitor {
					for (i, button) in &monitor.workspaces {
						if *i == id {
							button.add_css_class(ACTIVE_WORKSPACE_CLASS);
						} else {
							button.remove_css_class(ACTIVE_WORKSPACE_CLASS);
						}
					}
				}
			}
			Event::WorkspaceMoved(WorkspaceMovedEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
				monitor,
			}) => {
				let mut monitors = monitors.borrow_mut();
				let mut saved_button = None;
				clean_monitors(&mut monitors, |i, button| {
					if i == id {
						saved_button = Some(button.clone());
						true
					} else {
						false
					}
				});
				// should always be Some()
				if let Some(button) = saved_button {
					let monitor = monitors.entry(monitor).or_default();
					if monitor.workspaces.is_empty() {
						button.add_css_class(ACTIVE_WORKSPACE_CLASS);
					} else {
						button.remove_css_class(ACTIVE_WORKSPACE_CLASS);
					}
					monitor.insert_workspace(id, button);
				}
			}
			Event::ActiveWindowChanged(event) => {
				let current_window = event.as_ref().map(format_window);
				let mut windows = windows.borrow_mut();
				for window in &windows.1 {
					update_window(window, current_window.as_deref());
				}
				windows.0 = current_window;
			}
			Event::WindowOpened(event) => {
				let should_kill = AUTOKILL.contains(&event.window_title.as_str());
				if should_kill {
					// a window will be killed, triggering the sync in WindowClosed
					Dispatch::call_async(DispatchType::Custom(
						&format!(
							r#"hl.dsp.window.close({{ window = "address:{}" }})"#,
							event.window_address
						),
						"",
					))
					.await
					.context("Failed to close window")?;
				} else {
					sync_monitors(&monitors).await?;
				}
			}
			Event::WindowClosed(_) | Event::WindowMoved(_) => {
				sync_monitors(&monitors).await?;
			}
			_ => (),
		}
	}

	Ok(())
}

fn format_window(window: &WindowEventData) -> String {
	let mut title = html_escape::encode_text(&window.title).into_owned();
	if window.class == "kitty" {
		title = "  ".to_owned() + &title;
	}
	for (pattern, replacement) in REWRITES.iter() {
		title = pattern.replace_all(&title, *replacement).into_owned();
	}
	title
}

fn update_window(label: &Label, title: Option<&str>) {
	let Some(title) = title else {
		label.set_visible(false);
		return;
	};

	label.set_visible(true);
	label.set_markup(title);
	label.set_better_tooltip_markup(Some(title.to_owned()));
}

async fn sync_monitors(monitors: &Rc<RefCell<HashMap<String, Monitor>>>) -> anyhow::Result<()> {
	let workspaces = Workspaces::get_async().await?.to_vec();

	let mut monitors = monitors.borrow_mut();
	let mut ids: HashSet<_> = monitors
		.values()
		.flat_map(|m| m.workspaces.keys().copied())
		.collect();

	// this will create and delete workspaces to sync our state, but it won't
	// move workspaces between monitors (and will create a duplicate workspace
	// if that kind of desync is present)
	for workspace in workspaces {
		let Some(id) = workspace.id else {
			continue;
		};

		ids.remove(&id);
		let monitor = monitors.entry(workspace.monitor).or_default();
		if let Some(button) = monitor.workspaces.get(&id) {
			button.set_point_count(u32::from(workspace.windows));
		} else {
			let button = create_button(id);
			button.set_point_count(u32::from(workspace.windows));

			monitor.insert_workspace(id, button);
		}
	}

	clean_monitors(&mut monitors, |id, _| ids.contains(&id));

	Ok(())
}

fn clean_monitors(
	monitors: &mut HashMap<String, Monitor>,
	mut remove: impl FnMut(WorkspaceId, &Constellation) -> bool,
) {
	monitors.retain(|_, monitor| {
		monitor.workspaces.retain(|id, button| {
			if remove(*id, button) {
				if let Some(container) = &monitor.container {
					container.remove(button);
				}
				false
			} else {
				true
			}
		});

		if monitor.workspaces.len() == 1
			&& let Some(button) = monitor.workspaces.values().next()
		{
			button.add_css_class(ACTIVE_WORKSPACE_CLASS);
		}

		!monitor.workspaces.is_empty() || monitor.container.is_some()
	});
}

fn create_button(id: WorkspaceId) -> Constellation {
	let button = Constellation::new();
	button.connect_clicked(move |_| {
		glib::spawn_future_local(async move {
			if let Err(e) = Dispatch::call_async(DispatchType::Custom(
				&format!("hl.dsp.focus({{ workspace = {id} }})"),
				"",
			))
			.await
			{
				error!("Failed to change workspace: {e:?}");
			}
		});
	});
	button
}
