use cef::*;

use crate::browser;

wrap_app! {
    pub struct TeamsApp;

    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(cmd) = command_line else { return; };
            let mut switches: Vec<String> = [
                "disable-extensions",
                "disable-sync",
                "disable-translate",
                "disable-background-networking",
                "disable-component-update",
                // Strip Chromium features that chat apps never need and that
                // otherwise spam the console with device-enumeration errors.
                "disable-features=TranslateUI,HardwareMediaKeyHandling,MediaRouter,WebUSB,WebBluetooth,HidBlocklist",
                // Enable PipeWire-based screen capture on Linux/Wayland — without
                // it getDisplayMedia silently fails outside X11.
                "enable-features=WebRtcPipeWireCapturer",
                // CEF's Alloy runtime ships without a desktop-source picker UI,
                // so getDisplayMedia normally hangs after the permission grant
                // because Chromium has no way to ask the user *which* screen to
                // share. Auto-pick the first matching source so screen sharing
                // is at least functional. Trade-off: the user can't choose
                // between monitors or share a single window — both fall back to
                // sharing the primary screen. A proper in-app picker (enumerate
                // sources via OS APIs, IPC to renderer, custom HTML chooser) is
                // tracked as future work.
                "auto-select-desktop-capture-source=Entire screen|Screen \\d+",
                "autoplay-policy=no-user-gesture-required",
                // Throttle background tabs hard when Teams is hidden.
                "enable-aggressive-background-gc",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();

            // Opt-in remote debugging: set RUSTYTEAMS_DEBUG_PORT=9222 and
            // browse to http://localhost:9222 from Chrome/Edge to get
            // DevTools externally (a workaround while in-app DevTools is off).
            if let Ok(port) = std::env::var("RUSTYTEAMS_DEBUG_PORT") {
                switches.push(format!("remote-debugging-port={port}"));
                switches.push("remote-allow-origins=*".to_string());
            }

            for switch in &switches {
                let switch = switch.as_str();
                let (name, value) = match switch.split_once('=') {
                    Some((n, v)) => (n, Some(v)),
                    None => (switch, None),
                };
                let name = CefString::from(name);
                if let Some(v) = value {
                    let value = CefString::from(v);
                    cmd.append_switch_with_value(Some(&name), Some(&value));
                } else {
                    cmd.append_switch(Some(&name));
                }
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(TeamsBrowserProcessHandler::new())
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(crate::handlers::render_process::TeamsRenderProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    pub struct TeamsBrowserProcessHandler;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            // Smoke-test hook: when RUSTYTEAMS_SMOKE is set, exercise the full
            // CEF bring-up + clean shutdown WITHOUT opening a window (keeps the
            // smoke test headless-friendly). See tests/smoke.rs.
            //
            // on_context_initialized fires synchronously *inside* initialize(),
            // before main() reaches run_message_loop(). Calling quit_message_loop()
            // directly here is a no-op — there is no running loop to quit, so the
            // app would then block in run_message_loop() forever. Instead post the
            // quit onto the UI-thread task queue: it runs the instant the loop
            // starts pumping, mirroring how life_span.rs quits from inside it.
            if std::env::var_os("RUSTYTEAMS_SMOKE").is_some() {
                post_task(ThreadId::UI, Some(&mut SmokeQuitTask::new()));
                return;
            }
            browser::create_main_window();
        }
    }
}

wrap_task! {
    struct SmokeQuitTask;

    impl Task {
        fn execute(&self) {
            quit_message_loop();
        }
    }
}
