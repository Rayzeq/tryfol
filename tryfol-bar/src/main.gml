use gtk::{
	Align, ApplicationWindow, Button, Label, Revealer,
	RevealerTransitionType, Box, pango::EllipsizeMode
};
use things::StopFuckingWithMyClockLayout;

ApplicationWindow #root {
	application: app
	height_request: 40

	@child Box #main {
		layout_manager: &StopFuckingWithMyClockLayout::new()

		Box {
			Box #workspaces .module {}

			Box #mpris .module {
				visible: false
				// explicitly set hexpand to false to prevent it from being inherited
				// by the popover's content
				hexpand_set: true

				Revealer #mpris_left_revealer {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500

					@child Button #mpris_previous .left {
						label: "󰒫"
					}
				}

				Button #mpris_play_pause {
					@child Label #mpris_label {
						single_line_mode: true
						ellipsize: EllipsizeMode::End
					}
				}

				Revealer #mpris_right_revealer {
					transition_type: RevealerTransitionType::SlideRight
					transition_duration: 500

					@child Button #mpris_next .right {
						label: "󰒬"
					}
				}
			}

			Label #window .module {
				single_line_mode: true
				ellipsize: EllipsizeMode::End
				visible: false
			}

			Box #systray .module {
				spacing: 2
			}
		}

		Button #clock .module {
			@child Label #clock_label {}
		}

		Box  {
			halign: Align::End

			Box #connectivity .module {
				Box #bluetooth .left {
					Button #bluetooth_button {
						label: "󰂯"
					}

					Box #bluetooth_connected_devices .right {
						visible: false
						spacing: 10
					}

					Revealer #bluetooth_revealer {
						transition_type: RevealerTransitionType::SlideLeft
						transition_duration: 500

						@child Box #bluetooth_devices .right {
							spacing: 10
						}
					}
				}

				Box #network {
					Revealer #network_revealer {
						transition_type: RevealerTransitionType::SlideRight
						transition_duration: 500

						@child Label #network_stats .left {}
					}

					Label #network_icon {}
				}
			}

			Box #temperatures .module {
				Label .left {
					label: ""
				}

				Label #temperatures_cpu {}

				Revealer #temperatures_hidden {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500

					@child Label #temperatures_disk .right {}
				}
			}

			Box #memory .module {
				Label {
					label: " "
				}

				Revealer #memory_left_revealer {
					transition_type: RevealerTransitionType::SlideRight
					transition_duration: 500
					reveal_child: true

					@child Label #memory_percent {}
				}

				Revealer #memory_right_revealer{
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500

					@child Box {
						Label #memory_absolute .left {}
						Label #memory_cache {}
						Label #memory_swap .right {}
					}
				}
			}

			Box #cpu .module {
				Label #cpu_percent {}

				Revealer #cpu_revealer {
					transition_type: RevealerTransitionType::SlideLeft
					transition_duration: 500

					@child Label #cpu_frequency {}
				}
			}

			Box #battery .module {
				Box .left {
					Label #battery_percentage {}

					Revealer #battery_revealer {
						transition_type: RevealerTransitionType::SlideLeft
						transition_duration: 500

						@child Box {
							Label #battery_time_to .right {}
							Label #battery_health .right {}
						}
					}
				}

				Label #brightness {}

				Button #darkman .right {
					label: ""
				}
			}

			Box #audio .module {
				Button #audio_input .left {}
				Button #audio_output {}
			}

			Button #power .module {
				label: ""
			}
		}
	}
}