use std::{
	cell::{Cell, RefCell},
	collections::HashMap,
	rc::Rc,
	sync::LazyLock,
};

use futures::StreamExt;
use gtk4::{
	Box, Label,
	gdk::Monitor,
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
			Regex::new(r"(.*) — Mozilla Firefox Private Browsing").unwrap(),
			"<span foreground=\"#b13dff\">󰈹</span>  $1",
		),
		(Regex::new(r"(.*) — Mozilla Firefox").unwrap(), "󰈹  $1"),
		(Regex::new(r"(.*) - Sublime Text \(.*\)").unwrap(), "  $1"),
		(Regex::new(r"(.*) - Discord").unwrap(), "󰙯  $1"),
		// remove space between icons
		(Regex::new(r"([>󰀁-󱫰-])  ([<󰀁-󱫰-])").unwrap(), "$1 $2"),
	]
});

#[derive(Default)]
struct WorkspaceState {
	container: Box,
	current_active: Option<Constellation>,
	buttons: HashMap<WorkspaceId, Constellation>,
}

#[derive(Default)]
struct WorkspacesState {
	last_fetch: HashMap<WorkspaceId, (String, u16)>,
	boxes: HashMap<String, WorkspaceState>,
}

pub struct Module {
	workspaces: Rc<RefCell<WorkspacesState>>,
	windows: Rc<RefCell<(Option<String>, Vec<Label>)>>,
}

impl Module {
	pub fn new() -> Self {
		let workspaces: Rc<RefCell<WorkspacesState>> = Rc::default();
		let windows: Rc<RefCell<(Option<String>, Vec<Label>)>> = Rc::default();
		glib::spawn_future_local(clone!(
			#[strong]
			workspaces,
			#[strong]
			windows,
			async move {
				if let Err(e) = run(workspaces, windows).await {
					error!("Error in Hyprland module: {e:?}");
				} else {
					error!("Hypland events stopped");
				}
			}
		));

		Self {
			workspaces,
			windows,
		}
	}
}

impl super::Module for Module {
	fn add_monitor(&self, monitor: &Monitor, main: &MainWindow) {
		let mut windows = self.windows.borrow_mut();
		update_window(&main.window, windows.0.as_deref());
		windows.1.push(main.window.clone());

		let finish_init =
			|name: &str, container: &Box, workspaces: &Rc<RefCell<WorkspacesState>>| {
				let mut workspaces = workspaces.borrow_mut();

				let mut buttons = HashMap::new();
				for (id, (monitor, windows)) in &workspaces.last_fetch {
					if *monitor == name {
						create_workspace(container, *id, *windows, &mut buttons);
					}
				}

				let current_active = if buttons.len() == 1
					&& let Some(button) = buttons.values().next()
				{
					button.add_css_class("active");
					Some(button.clone())
				} else {
					None
				};

				workspaces.boxes.insert(
					name.to_string(),
					WorkspaceState {
						container: container.clone(),
						current_active,
						buttons,
					},
				);
			};

		if let Some(name) = monitor.connector() {
			finish_init(&name, &main.workspaces, &self.workspaces);
		} else {
			let signal_id = Rc::new(Cell::new(None));
			let id = monitor.connect_connector_notify(clone!(
				#[strong(rename_to = container)]
				main.workspaces,
				#[strong(rename_to = workspaces)]
				self.workspaces,
				#[strong]
				signal_id,
				move |monitor| {
					if let Some(name) = monitor.connector() {
						finish_init(&name, &container, &workspaces);
					}
					if let Some(id) = signal_id.take() {
						monitor.disconnect(id);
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

		let mut workspaces = self.workspaces.borrow_mut();
		workspaces
			.boxes
			.retain(|_, state| state.container != main.workspaces);
	}
}

async fn run(
	workspaces: Rc<RefCell<WorkspacesState>>,
	windows: Rc<RefCell<(Option<String>, Vec<Label>)>>,
) -> anyhow::Result<()> {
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

	let hworkspaces = fetch_workspaces().await?;
	{
		let mut workspaces = workspaces.borrow_mut();

		for (id, (monitor, windows)) in &hworkspaces {
			if let Some(state) = workspaces.boxes.get_mut(monitor) {
				create_workspace(&state.container, *id, *windows, &mut state.buttons);
			}
		}
		workspaces.last_fetch = hworkspaces;
	}

	let mut events = EventStream::new();
	while let Some(event) = events.next().await.transpose()? {
		match event {
			Event::WorkspaceAdded(WorkspaceEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
			}) => {
				let hworkspaces = fetch_workspaces().await?;
				let mut workspaces = workspaces.borrow_mut();
				if let Some((monitor, windows)) = hworkspaces.get(&id)
					&& let Some(state) = workspaces.boxes.get_mut(monitor)
				{
					create_workspace(&state.container, id, *windows, &mut state.buttons);
				}
				// keep previous workspaces because WorkspaceDeleted will be fired just after
				workspaces.last_fetch.extend(hworkspaces);
			}
			Event::WorkspaceDeleted(WorkspaceEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
			}) => {
				let mut workspaces = workspaces.borrow_mut();
				if let Some(monitor) = workspaces.last_fetch.remove(&id).map(|x| x.0)
					&& let Some(state) = workspaces.boxes.get_mut(&monitor)
					&& let Some(button) = state.buttons.remove(&id)
				{
					state.container.remove(&button);
				}
			}
			Event::WorkspaceChanged(WorkspaceEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
			}) => {
				let mut workspaces = workspaces.borrow_mut();
				if let Some(monitor) = workspaces.last_fetch.get(&id).map(|x| x.0.clone())
					&& let Some(state) = workspaces.boxes.get_mut(&monitor)
					&& let Some(button) = state.buttons.get(&id)
				{
					if let Some(current_active) = &state.current_active {
						current_active.remove_css_class("active");
					}
					button.add_css_class("active");
					state.current_active = Some(button.clone());
				}
			}
			Event::WorkspaceMoved(WorkspaceMovedEventData {
				name: _,
				id: WorkspaceAddress::Regular(id),
				monitor,
			}) => {
				let mut workspaces = workspaces.borrow_mut();
				if let Some((previous_monitor, window_count)) = workspaces.last_fetch.remove(&id)
					&& let Some(previous_state) = workspaces.boxes.get_mut(&previous_monitor)
					&& let Some(button) = previous_state.buttons.remove(&id)
				{
					previous_state.container.remove(&button);
					button.remove_css_class("active");
					if let Some(state) = workspaces.boxes.get_mut(&monitor) {
						add_workspace(&state.container, id, &mut state.buttons, button);
					}
					workspaces.last_fetch.insert(id, (monitor, window_count));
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
				if should_kill
					&& let Err(e) = Dispatch::call_async(DispatchType::Custom(
						&format!(
							r#"hl.dsp.window.close({{ window = "address:{}" }})"#,
							event.window_address
						),
						"",
					))
					.await
				{
					error!("Failed to close window: {e:?}");
				}
				update_workspaces(&workspaces).await?;
			}
			Event::WindowClosed(_) | Event::WindowMoved(_) => {
				update_workspaces(&workspaces).await?;
			}
			_ => (),
		}
	}

	Ok(())
}

fn format_window(window: &WindowEventData) -> String {
	let mut title = html_escape::encode_text(&window.title).into_owned();
	for (pattern, replacement) in REWRITES.iter() {
		title = pattern.replace(&title, *replacement).into_owned();
	}
	if window.class == "kitty" {
		title = "  ".to_owned() + &title;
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

async fn fetch_workspaces() -> anyhow::Result<HashMap<WorkspaceId, (String, u16)>> {
	let workspaces = Workspaces::get_async().await?.to_vec();
	Ok(workspaces
		.into_iter()
		.filter_map(|w| w.id.map(|id| (id, (w.monitor, w.windows))))
		.collect())
}

fn create_workspace(
	container: &Box,
	id: WorkspaceId,
	windows: u16,
	buttons: &mut HashMap<WorkspaceId, Constellation>,
) {
	let root = Constellation::new();
	root.set_point_count(u32::from(windows));

	root.connect_clicked(move |this| {
		glib::spawn_future_local(clone!(
			#[weak]
			this,
			async move {
				// trying to switch to the current workspace is an error
				if this.has_css_class("active") {
					return;
				}

				if let Err(e) = Dispatch::call_async(DispatchType::Custom(
					&format!("hl.dsp.focus({{ workspace = {id} }})"),
					"",
				))
				.await
				{
					error!("Failed to change workspace: {e:?}");
				}
			}
		));
	});

	add_workspace(container, id, buttons, root);
}

fn add_workspace(
	container: &Box,
	id: WorkspaceId,
	buttons: &mut HashMap<WorkspaceId, Constellation>,
	button: Constellation,
) {
	let previous = buttons
		.iter()
		.filter(|(i, _)| **i < id)
		.max_by_key(|(id, _)| **id)
		.map(|(_, button)| button);
	container.insert_child_after(&button, previous);
	buttons.insert(id, button);
}

async fn update_workspaces(workspaces: &Rc<RefCell<WorkspacesState>>) -> anyhow::Result<()> {
	let hworkspaces = fetch_workspaces().await?;
	let mut workspaces = workspaces.borrow_mut();
	for (id, (monitor, windows)) in &hworkspaces {
		if let Some(state) = workspaces.boxes.get(monitor)
			&& let Some(button) = state.buttons.get(id)
		{
			button.set_point_count(u32::from(*windows));
		}
	}

	// keep previous workspaces because WorkspaceDeleted will be fired
	// just after WindowMoved
	workspaces.last_fetch.extend(hworkspaces);

	Ok(())
}
