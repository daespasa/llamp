use super::Lab;
use gpui::{
    Application, Bounds, Context, FocusHandle, KeyDownEvent, Render, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size,
};

struct View {
    lab: Lab,
    focus: FocusHandle,
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = window.viewport_size();
        self.lab.resize(
            f32::from(bounds.width) as usize,
            f32::from(bounds.height) as usize,
        );
        div()
            .track_focus(&self.focus)
            .bg(rgb(0))
            .size_full()
            .overflow_hidden()
            .font_family("DejaVu Sans Mono")
            .text_size(px(16.))
            .line_height(px(20.))
            .text_color(rgb(0xe0e8ef))
            .p(px(12.))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let k = &event.keystroke;
                let key = if k.modifiers.control {
                    &k.key
                } else {
                    k.key_char
                        .as_ref()
                        .filter(|s| !s.chars().any(char::is_control))
                        .unwrap_or(&k.key)
                };
                match this.lab.key(key, k.modifiers.control, k.modifiers.shift) {
                    Ok(true) => window.remove_window(),
                    Ok(false) => cx.notify(),
                    Err(e) => eprintln!("PTY: {e}"),
                }
            }))
            .child(
                div()
                    .text_color(rgb(0x7ce0cc))
                    .h(px(32.))
                    .whitespace_nowrap()
                    .child(self.lab.header("GPUI")),
            )
            .children(
                self.lab
                    .lines()
                    .into_iter()
                    .map(|line| div().h(px(20.)).whitespace_nowrap().child(line)),
            )
    }
}
pub fn run() {
    Application::new().run(|cx| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1300.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                if let Some(gpu) = window.gpu_specs() {
                    eprintln!(
                        "Renderer: {} software={}",
                        gpu.device_name, gpu.is_software_emulated
                    );
                }
                window.set_window_title("Llamp Lab GPUI");
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window);
                    let (send, recv) = async_channel::bounded(1);
                    let lab = Lab::new(send).expect("PTY");
                    cx.spawn(async move |view, cx| {
                        while recv.recv().await.is_ok() {
                            if view
                                .update(
                                    cx,
                                    |v: &mut View, cx| {
                                        if v.lab.reap() { cx.quit() } else { cx.notify() }
                                    },
                                )
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                    View { focus, lab }
                })
            },
        )
        .expect("GPUI window");
        cx.activate(true);
    });
}
