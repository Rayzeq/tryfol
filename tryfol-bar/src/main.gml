use gtk4::{
	Align, ApplicationWindow, ArrowType, Box, Button, Calendar, EventControllerMotion,
	EventControllerScroll, EventControllerScrollFlags, Label, MenuButton, Popover, Revealer,
	RevealerTransitionType, glib::DateTime, pango::EllipsizeMode,
};
use things::StopFuckingWithMyClockLayout;

ApplicationWindow #root {
	application: app

	@child Box #main {
		layout_manager: &StopFuckingWithMyClockLayout::new()
		height_request: 34

		Box {
			Box #workspaces .module {}

			Box #mpris .module {
				visible: false
				// explicitly set hexpand to false to prevent it from being inherited
				// by the popover's content
				hexpand_set: true

				@controller EventControllerMotion {}

				Revealer {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500
					reveal_child <- @EventControllerMotion.contains_pointer

					@child Button #mpris_previous .left {
						label: "󰒫"
					}
				}

				Button #mpris_play_pause {
					@child Label #mpris_label {
						single_line_mode: true
						ellipsize: EllipsizeMode::End
						width_chars: 1
					}
				}

				Revealer {
					transition_type: RevealerTransitionType::SlideRight
					transition_duration: 500
					reveal_child <- @EventControllerMotion.contains_pointer

					@child Button #mpris_next .right {
						label: "󰒬"
					}
				}
			}

			Label #window .module {
				visible: false

				use_markup: true
				single_line_mode: true
				ellipsize: EllipsizeMode::End
				width_chars: 1
				has_tooltip: true
			}

			Box #systray .module {
				spacing: 2
			}
		}

		MenuButton #clock .module {
			direction: ArrowType::None

			@popover Popover #calendar {
				has_arrow: false

				@child Calendar {
					show_week_numbers: true
					map => {
						let _ = DateTime::now_local().map(|date| self.set_date(&date));
					}
				}
			}
		}

		Box {
			halign: Align::End

			Box #connectivity .module {
				Box #bluetooth .left {
					@controller EventControllerMotion {}

					Button #bluetooth_button {
						label: "󰂯"
					}

					Box #bluetooth_connected_devices .right {
						visible: false
						spacing: 10
					}

					Revealer {
						transition_type: RevealerTransitionType::SlideLeft
						transition_duration: 500
						reveal_child <- @EventControllerMotion.contains_pointer

						@child Box #bluetooth_devices .right {
							spacing: 10
						}
					}
				}

				Box #network {
					@controller EventControllerMotion {}

					Revealer {
						transition_type: RevealerTransitionType::SlideRight
						transition_duration: 500
						reveal_child <- @EventControllerMotion.contains_pointer

						@child Label #network_stats .left {}
					}

					Label #network_icon {}
				}
			}

			Box #temperatures .module {
				@controller EventControllerMotion {}

				Label .left {
					label: ""
				}

				Label #temperatures_cpu {}

				Revealer {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500
					reveal_child <- @EventControllerMotion.contains_pointer

					@child Label #temperatures_disk .right {}
				}
			}

			Box #memory .module {
				@controller EventControllerMotion {}

				Label {
					label: " "
				}

				Revealer {
					transition_type: RevealerTransitionType::SlideRight
					transition_duration: 500
					reveal_child <- !@EventControllerMotion.contains_pointer

					@child Label #memory_percent {}
				}

				Revealer {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500
					reveal_child <- @EventControllerMotion.contains_pointer

					@child Box {
						Label #memory_absolute .left {}
						Label #memory_cache {}
						Label #memory_swap .right {}
					}
				}
			}

			Box #cpu .module {
				@controller EventControllerMotion {}

				Label #cpu_percent {}

				Revealer {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500
					reveal_child <- @EventControllerMotion.contains_pointer

					@child Label #cpu_frequency {}
				}
			}

			Box #power .module {
				Box #battery .left {
					// main battery (need sub-box for the controller)
					Box {
						@controller EventControllerMotion {}

						Label #power_warning {
							visible: false
							label: " "
							has_tooltip: true
						}

						Label #battery_percentage {}

						Revealer {
							transition_type: RevealerTransitionType::SlideLeft
							transition_duration: 500
							reveal_child <- @EventControllerMotion.contains_pointer

							@child Box {
								Label #battery_time_to .right {}
								Label #battery_health .right {}
							}
						}
					}
				}

				Label #brightness {
					@controller EventControllerScroll #brightness_scroll_controller {
						flags: EventControllerScrollFlags::VERTICAL
					}
				}

				Button #darkman .right {}
			}

			Box #audio .module {
				Button #audio_input .left {
					@controller EventControllerScroll #audio_input_scroll_controller {
						flags: EventControllerScrollFlags::VERTICAL
					}
				}
				Button #audio_output {
					@controller EventControllerScroll #audio_output_scroll_controller {
						flags: EventControllerScrollFlags::VERTICAL
					}
				}
			}
		}
	}
}
