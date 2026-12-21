use std::time::{Duration, Instant};

use serde_json::json;

use super::*;

#[test]
fn a_picture_is_read_from_its_event() {
    let data = base64::engine::general_purpose::STANDARD.encode([0xff, 0xd8, 0xff]);
    let event = Event {
        method: "Page.screencastFrame".into(),
        params: json!({ "data": data, "sessionId": 7, "metadata": {} }),
        session: Some("page".into()),
    };
    let frame = Frame::of(&event).unwrap().unwrap();
    assert_eq!((frame.jpeg, frame.ack), (vec![0xff, 0xd8, 0xff], 7));
    let other = Event { method: "Page.loadEventFired".into(), params: json!({}), session: None };
    assert!(Frame::of(&other).is_none());
}

/// The page turns black on a press and white on the next. Its middle says which it is.
const PAGE: &str = "data:text/html,<body style='margin:0;height:100vh;background:white' \
    onmousedown=\"this.style.background=this.style.background=='white'?'black':'white'\">\
    <p style='font:14px sans-serif;margin:8px'>Crucible sees sharp letters</p></body>";

struct Measured {
    /// From the press to the decoded picture that shows it.
    seen: Vec<Duration>,
    /// Decoding one picture.
    decoded: Vec<Duration>,
    width: u32,
    height: u32,
    bytes: usize,
}

async fn measure(program: &Path, scale: f64, presses: usize) -> Result<Measured> {
    let (width, height) = (800, 600);
    let mut browser = Browser::launch(program, scale).await?;
    let page = browser.page(width, height, scale).await?;
    browser.call(Some(&page), "Page.navigate", json!({ "url": PAGE })).await?;
    while let Some(event) = browser.event().await {
        if event.method == "Page.loadEventFired" {
            break;
        }
    }
    // Without a size, Chromium shrinks the picture to one pixel a point.
    let (wide, high) = (f64::from(width) * scale, f64::from(height) * scale);
    let format =
        json!({ "format": "jpeg", "quality": 80, "everyNthFrame": 1, "maxWidth": wide, "maxHeight": high });
    browser.call(Some(&page), "Page.startScreencast", format).await?;
    let mut measured = Measured { seen: Vec::new(), decoded: Vec::new(), width: 0, height: 0, bytes: 0 };
    let mut dark = false;
    let mut pressed: Option<Instant> = None;
    let press = |at: f64, kind: &str| json!({ "type": kind, "x": at, "y": f64::from(height) / 2.0, "button": "left", "clickCount": 1 });
    while measured.seen.len() < presses {
        let event =
            tokio::time::timeout(PATIENCE, browser.event()).await?.context("the browser went away")?;
        let Some(frame) = Frame::of(&event) else { continue };
        let frame = frame?;
        browser.call(Some(&page), "Page.screencastFrameAck", json!({ "sessionId": frame.ack })).await?;
        let started = Instant::now();
        let picture = image::load_from_memory(&frame.jpeg)?.to_rgba8();
        measured.decoded.push(started.elapsed());
        (measured.width, measured.height, measured.bytes) =
            (picture.width(), picture.height(), frame.jpeg.len());
        let middle = picture.get_pixel(picture.width() / 2, picture.height() / 2)[0];
        if let Some(at) = pressed
            && (middle < 128) == dark
        {
            measured.seen.push(at.elapsed());
            pressed = None;
        }
        if pressed.is_none() {
            // A little later, so that a press does not meet the picture before it.
            tokio::time::sleep(Duration::from_millis(30)).await;
            dark = !dark;
            pressed = Some(Instant::now());
            browser.call(Some(&page), "Input.dispatchMouseEvent", press(400.0, "mousePressed")).await?;
            browser.call(Some(&page), "Input.dispatchMouseEvent", press(400.0, "mouseReleased")).await?;
        }
    }
    browser.close().await;
    Ok(measured)
}

fn quantile(times: &[Duration], share: f64) -> f64 {
    let mut times: Vec<f64> = times.iter().map(|it| it.as_secs_f64() * 1000.0).collect();
    times.sort_by(f64::total_cmp);
    times[((times.len() - 1) as f64 * share).round() as usize]
}

/// Spike S4. Needs an installed Chromium, so it runs only by hand:
/// `cargo test -p crucible-browser --release -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs an installed Chromium"]
async fn how_soon_and_how_sharp() -> Result<()> {
    let program = find().context("no Chromium found; name one in CRUCIBLE_CHROMIUM")?;
    println!("{}", program.display());
    for scale in [1.0, 2.0] {
        let measured = measure(&program, scale, 40).await?;
        println!(
            "scale {scale}: {}×{} px, {} kB, press to picture p50 {:.1} ms p95 {:.1} ms, decoding p50 {:.1} ms",
            measured.width,
            measured.height,
            measured.bytes / 1024,
            quantile(&measured.seen, 0.5),
            quantile(&measured.seen, 0.95),
            quantile(&measured.decoded, 0.5),
        );
        // As many pixels as the window would draw: sharp on a screen of that density.
        assert_eq!((measured.width, measured.height), ((800.0 * scale) as u32, (600.0 * scale) as u32));
    }
    Ok(())
}
