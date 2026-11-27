use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use kpm_core::{
    CockpitSnapshot, DaemonResponse, DockerTelemetry, GpuTelemetry, TelemetrySnapshot,
};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::theme::Theme;

/// High-level outcome produced by handling an input event in the Bottom Telemetry Dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockAction {
    None,
    ToggleResources,
    Quit,
}

#[derive(Debug, Clone)]
struct StyledSegment {
    spans: Vec<(String, Style)>,
    width: usize,
}

impl StyledSegment {
    fn from_parts(parts: Vec<(String, Style)>) -> Self {
        let width = parts.iter().map(|(s, _)| s.width()).sum();
        Self { spans: parts, width }
    }

    fn single(text: String, style: Style) -> Self {
        let width = text.width();
        Self {
            spans: vec![(text, style)],
            width,
        }
    }
}

/// Pure state + Ratatui renderer + hitbox router for the single-line Bottom Telemetry Dock.
#[derive(Debug, Clone)]
pub struct DockApp {
    theme: Theme,
    snapshot: CockpitSnapshot,
    resources_hitbox: Option<Rect>,
}

impl DockApp {
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            snapshot: CockpitSnapshot::default(),
            resources_hitbox: None,
        }
    }

    /// Applies an authoritative `DaemonResponse` received from `kpm-daemon`.
    pub fn apply_response(&mut self, response: DaemonResponse) {
        if let DaemonResponse::Snapshot(snap) = response {
            self.snapshot = snap;
        }
    }

    /// Handles a keyboard or mouse event inside the Bottom Telemetry Dock.
    pub fn handle_event(&mut self, ev: Event) -> DockAction {
        match ev {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind: KeyEventKind::Press | KeyEventKind::Repeat,
                ..
            }) => match code {
                KeyCode::Char('q') => DockAction::Quit,
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => DockAction::Quit,
                KeyCode::Char('r') => DockAction::ToggleResources,
                _ => DockAction::None,
            },
            Event::Mouse(mouse) => {
                if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                    && let Some(rect) = self.resources_hitbox
                    && rect_contains(rect, mouse.column, mouse.row)
                {
                    return DockAction::ToggleResources;
                }
                DockAction::None
            }
            _ => DockAction::None,
        }
    }

    /// Renders a restrained single-line telemetry bar adapted to `area.width`.
    pub fn render(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.resources_hitbox = None;
        if area.width == 0 || area.height == 0 {
            return;
        }

        let line_rect = Rect::new(area.x, area.y, area.width, 1);
        let max_width = area.width as usize;

        let default_telemetry = TelemetrySnapshot::default();
        let telemetry = self
            .snapshot
            .telemetry
            .as_ref()
            .unwrap_or(&default_telemetry);

        let (left_segments, right_label) = self.select_layout(telemetry, max_width);
        let divider_str = " │ ";
        let divider_width = divider_str.width();

        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut left_width = 0usize;

        // Leading 1-space padding when there is room.
        if max_width >= 20 {
            spans.push(Span::styled(" ", self.theme.surface_style()));
            left_width += 1;
        }

        for (idx, seg) in left_segments.iter().enumerate() {
            if idx > 0 {
                spans.push(Span::styled(divider_str, self.theme.muted_style()));
                left_width += divider_width;
            }
            for (text, style) in &seg.spans {
                spans.push(Span::styled(text.clone(), *style));
            }
            left_width += seg.width;
        }

        if let Some(right) = right_label {
            let right_width = right.width();
            let trailing_pad = usize::from(max_width >= 20);
            let gap = max_width
                .saturating_sub(left_width)
                .saturating_sub(right_width)
                .saturating_sub(trailing_pad);
            if gap > 0 {
                spans.push(Span::styled(" ".repeat(gap), self.theme.surface_style()));
                let btn_x = area.x + (left_width + gap) as u16;
                self.resources_hitbox = Some(Rect::new(btn_x, area.y, right_width as u16, 1));
                spans.push(Span::styled(right, self.theme.muted_style()));
                if trailing_pad > 0 {
                    spans.push(Span::styled(" ", self.theme.surface_style()));
                }
            }
        }

        let clipped = clip_spans_to_width(spans, max_width);
        frame.render_widget(
            Paragraph::new(Line::from(clipped)).style(self.theme.surface_style()),
            line_rect,
        );
    }

    fn select_layout<'a>(
        &self,
        telemetry: &TelemetrySnapshot,
        max_width: usize,
    ) -> (Vec<StyledSegment>, Option<&'a str>) {
        let cpu = self.cpu_segment(telemetry.cpu_percent);
        let ram = self.ram_segment(telemetry.ram_used_bytes, telemetry.ram_total_bytes);
        let gpu_full = self.gpu_segment(&telemetry.gpu, false);
        let gpu_compact = self.gpu_segment(&telemetry.gpu, true);
        let net_full = self.net_segment(
            telemetry.net_rx_bytes_per_sec,
            telemetry.net_tx_bytes_per_sec,
            false,
        );
        let net_compact = self.net_segment(
            telemetry.net_rx_bytes_per_sec,
            telemetry.net_tx_bytes_per_sec,
            true,
        );
        let docker_full = self.docker_segment(&telemetry.docker, false);
        let docker_compact = self.docker_segment(&telemetry.docker, true);

        let variants: Vec<(Vec<StyledSegment>, Option<&str>)> = vec![
            // Tier 0: Full telemetry + Resources button
            (
                vec![
                    cpu.clone(),
                    ram.clone(),
                    gpu_full,
                    net_full,
                    docker_full,
                ],
                Some("Resources"),
            ),
            // Tier 1: Compact GPU/Net/Docker + Resources button
            (
                vec![
                    cpu.clone(),
                    ram.clone(),
                    gpu_compact.clone(),
                    net_compact,
                    docker_compact.clone(),
                ],
                Some("Resources"),
            ),
            // Tier 2: Drop Net + Resources
            (
                vec![
                    cpu.clone(),
                    ram.clone(),
                    gpu_compact,
                    docker_compact.clone(),
                ],
                Some("Resources"),
            ),
            // Tier 3: Drop GPU + Resources
            (
                vec![cpu.clone(), ram.clone(), docker_compact.clone()],
                Some("Resources"),
            ),
            // Tier 4: Compact "Res" button
            (
                vec![cpu.clone(), ram.clone(), docker_compact],
                Some("Res"),
            ),
            // Tier 5: Keep CPU + RAM + Res
            (vec![cpu.clone(), ram.clone()], Some("Res")),
            // Tier 6: Keep CPU + RAM only
            (vec![cpu.clone(), ram], None),
            // Tier 7: CPU only
            (vec![cpu], None),
        ];

        let outer_pad = if max_width >= 20 { 2 } else { 0 };
        let divider_width = " │ ".width();

        for (segs, right) in &variants {
            let segs_width: usize = segs.iter().map(|s| s.width).sum();
            let dividers_width = segs.len().saturating_sub(1) * divider_width;
            let right_width = right.map_or(0, |r| 1 + r.width());
            let needed = outer_pad + segs_width + dividers_width + right_width;
            if needed <= max_width {
                return (segs.clone(), *right);
            }
        }

        variants
            .into_iter()
            .last()
            .expect("at least one fallback layout variant")
    }

    fn cpu_segment(&self, cpu_percent: Option<f32>) -> StyledSegment {
        match cpu_percent {
            Some(pct) => {
                let style = self.threshold_style(pct, 60.0, 85.0);
                StyledSegment::single(format!("CPU {:.0}%", pct.clamp(0.0, 100.0)), style)
            }
            None => StyledSegment::single("CPU --%".to_string(), self.theme.muted_style()),
        }
    }

    fn ram_segment(&self, used_bytes: u64, total_bytes: u64) -> StyledSegment {
        if total_bytes == 0 {
            return StyledSegment::single("RAM --".to_string(), self.theme.muted_style());
        }
        let used_gib = used_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let total_gib = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let pct = (used_bytes as f64 / total_bytes as f64 * 100.0) as f32;
        let style = self.threshold_style(pct, 70.0, 90.0);
        StyledSegment::single(format!("RAM {used_gib:.1}/{total_gib:.1}G"), style)
    }

    fn gpu_segment(&self, gpu: &GpuTelemetry, compact: bool) -> StyledSegment {
        match gpu {
            GpuTelemetry::Unavailable => {
                StyledSegment::single("GPU n/a".to_string(), self.theme.muted_style())
            }
            GpuTelemetry::Available {
                util_percent,
                vram_used_mb,
                vram_total_mb,
                ..
            } => {
                let pct_for_threshold = util_percent.or_else(|| match (vram_used_mb, vram_total_mb)
                {
                    (Some(u), Some(t)) if *t > 0 => Some((*u as f32 / *t as f32) * 100.0),
                    _ => None,
                });
                let style = pct_for_threshold
                    .map(|p| self.threshold_style(p, 60.0, 85.0))
                    .unwrap_or_else(|| self.theme.surface_style());

                let util_part = util_percent.map(|u| format!("{:.0}%", u.clamp(0.0, 100.0)));
                let vram_part = if compact {
                    None
                } else if let (Some(u), Some(t)) = (vram_used_mb, vram_total_mb) {
                    let u_gb = *u as f64 / 1024.0;
                    let t_gb = *t as f64 / 1024.0;
                    Some(format!("{u_gb:.1}/{t_gb:.1}G"))
                } else {
                    None
                };

                let label = match (util_part, vram_part) {
                    (Some(u), Some(v)) => format!("GPU {u} {v}"),
                    (Some(u), None) => format!("GPU {u}"),
                    (None, Some(v)) => format!("GPU {v}"),
                    (None, None) => "GPU on".to_string(),
                };
                StyledSegment::single(label, style)
            }
        }
    }

    fn net_segment(&self, rx_bps: u64, tx_bps: u64, compact: bool) -> StyledSegment {
        let rx = format_rate(rx_bps, compact);
        let tx = format_rate(tx_bps, compact);
        StyledSegment::single(format!("↓{rx} ↑{tx}"), self.theme.surface_style())
    }

    fn docker_segment(&self, docker: &DockerTelemetry, compact: bool) -> StyledSegment {
        match docker {
            DockerTelemetry::Off => {
                StyledSegment::single("Docker off".to_string(), self.theme.muted_style())
            }
            DockerTelemetry::Running { running_count, .. } => {
                if compact {
                    let style = if *running_count > 0 {
                        self.theme.surface_style()
                    } else {
                        self.theme.muted_style()
                    };
                    StyledSegment::single(format!("Docker {running_count}"), style)
                } else {
                    let (dot, dot_style, text_style) = if *running_count > 0 {
                        (
                            "● ",
                            self.theme.ok_accent_style(),
                            self.theme.surface_style(),
                        )
                    } else {
                        ("○ ", self.theme.muted_style(), self.theme.muted_style())
                    };
                    StyledSegment::from_parts(vec![
                        (dot.to_string(), dot_style),
                        (format!("Docker {running_count}"), text_style),
                    ])
                }
            }
        }
    }

    fn threshold_style(&self, pct: f32, warn_at: f32, crit_at: f32) -> Style {
        if pct >= crit_at {
            self.theme.critical_style()
        } else if pct >= warn_at {
            self.theme.warning_style()
        } else {
            self.theme.surface_style()
        }
    }
}

fn format_rate(bytes_per_sec: u64, compact: bool) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes_per_sec as f64;
    let suffix = if compact { "" } else { "/s" };

    if b < KIB {
        format!("{bytes_per_sec}B{suffix}")
    } else if b < MIB {
        let kb = b / KIB;
        if kb >= 10.0 {
            format!("{kb:.0}KB{suffix}")
        } else {
            format!("{kb:.1}KB{suffix}")
        }
    } else if b < GIB {
        let mb = b / MIB;
        if mb >= 10.0 {
            format!("{mb:.0}MB{suffix}")
        } else {
            format!("{mb:.1}MB{suffix}")
        }
    } else {
        let gb = b / GIB;
        format!("{gb:.1}GB{suffix}")
    }
}

fn rect_contains(rect: Rect, x: u16, y: u16) -> bool {
    x >= rect.x
        && x < rect.x.saturating_add(rect.width)
        && y >= rect.y
        && y < rect.y.saturating_add(rect.height)
}

fn clip_spans_to_width(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Span<'static>> {
    let mut remaining = max_width;
    let mut out = Vec::new();
    for span in spans {
        if remaining == 0 {
            break;
        }
        let mut kept = String::new();
        for ch in span.content.chars() {
            let w = ch.width().unwrap_or(0);
            if w > remaining {
                break;
            }
            remaining -= w;
            kept.push(ch);
        }
        if !kept.is_empty() {
            out.push(Span::styled(kept, span.style));
        }
    }
    out
}
