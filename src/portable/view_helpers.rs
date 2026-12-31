use chrono::{DateTime, Datelike, Local};

pub fn date_labels(apple_seconds: f64) -> (String, String) {
    let Some(date) = DateTime::from_timestamp((apple_seconds + 978307200.).floor() as i64, 0)
        .map(|v| v.with_timezone(&Local))
    else {
        return ("Unknown date".into(), String::new());
    };
    let today = Local::now().date_naive();
    let day = if date.date_naive() == today {
        "Today".into()
    } else if Some(date.date_naive()) == today.pred_opt() {
        "Yesterday".into()
    } else if date.year() == today.year() {
        date.format("%A, %B %e").to_string()
    } else {
        date.format("%B %e, %Y").to_string()
    };
    (day, date.format("%H:%M").to_string())
}
pub fn symbol(name: &str) -> String {
    let path = match name {
        "waveform" => "M3 10v4m4-7v10m5-15v20m5-16v12m4-10v6",
        "mic" => "M9 6a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0zM5 11v1a7 7 0 0 0 14 0v-1m-7 8v3m-3 0h6",
        "doc.text" => "M5 3h9l5 5v13H5zM14 3v6h5M8 13h8m-8 4h6",
        "key" => "M14 4a5 5 0 1 1-2 9l-7 7H2v-3l8-8a5 5 0 0 1 4-5zm3 3h.01",
        "house" => "M3 10l9-7 9 7v10h-6v-7H9v7H3z",
        "clock.arrow.circlepath" | "clock.fill" => "M3 12a9 9 0 1 0 2-6M3 3v5h5m4-2v6l4 2",
        "command" => "M8 8H5a3 3 0 1 1 3-3v14a3 3 0 1 1-3-3h14a3 3 0 1 1-3 3V5a3 3 0 1 1 3 3z",
        "circle.lefthalf.filled" => "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm0 1v16",
        "slider.horizontal.3" => "M3 6h7m4 0h7M3 12h12m4 0h2M3 18h3m4 0h11M10 3v6m5 0v6m-9 0v6",
        "hand.raised" => {
            "M7 12V6a1.5 1.5 0 0 1 3 0v5-7a1.5 1.5 0 0 1 3 0v7-6a1.5 1.5 0 0 1 3 0v7-4a1.5 1.5 0 0 1 3 0v6c0 6-3 8-7 8-3 0-5-2-7-5l-2-4q-1-4 2-2z"
        }
        "arrow.clockwise" => "M20 10a8 8 0 1 0 0 6m0-12v6h-6",
        "arrow.right" => "M4 12h16m-6-6 6 6-6 6",
        "checkmark.circle.fill" => "M12 3a9 9 0 1 0 .1 0M7 12l3 3 7-7",
        "doc.on.clipboard" => "M8 5H5v16h14V5h-3m-7-2h6v4H9z",
        "doc.on.doc" => "M8 8h12v13H8zM5 16H3V3h12v2",
        "trash" => "M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 9v8m4-8v8",
        "cpu" => "M7 7h10v10H7zM10 3v4m4-4v4m-4 10v4m4-4v4M3 10h4m-4 4h4m10-4h4m-4 4h4",
        "arrow.down.circle" => "M12 3a9 9 0 1 0 .1 0M12 7v9m-4-4 4 4 4-4",
        "xmark" => "M6 6l12 12M18 6 6 18",
        "waveform.slash" => "M2 12h3l2-5 4 11 3-8 2 2h6M3 3l18 18",
        "stop.fill" => "M6 6h12v12H6z",
        "exclamationmark.triangle.fill" => "M12 3 2 21h20zM12 9v5m0 2v1",
        "circle.dashed" => "M12 3a9 9 0 1 0 .1 0",
        _ => "M12 3a9 9 0 1 0 .1 0M12 7v6m0 3v1",
    };
    format!(
        "<svg aria-hidden='true' class='portable-icon' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'><path d='{path}'/></svg>"
    )
}
