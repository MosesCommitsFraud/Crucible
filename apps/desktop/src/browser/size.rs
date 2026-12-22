//! How large a page takes itself to be: as its place, or a size of its own such as that of a phone. The devices are those
//! of Chromium's developer tools, chosen as in DevBench, see THIRD_PARTY_NOTICES.md.

use serde::{Deserialize, Serialize};

/// The least and the most points of a side.
pub const SIDE: (u16, u16) = (240, 3840);
/// The most points in all.
const AREA: u32 = 3840 * 2160;

pub struct Device {
    /// What it is saved by.
    id: &'static str,
    pub name: &'static str,
    pub width: u16,
    pub height: u16,
}

const fn device(id: &'static str, name: &'static str, width: u16, height: u16) -> Device {
    Device { id, name, width, height }
}

pub const DEVICES: [Device; 17] = [
    device("iphone-se", "iPhone SE", 375, 667),
    device("iphone-xr", "iPhone XR", 414, 896),
    device("iphone-12-pro", "iPhone 12 Pro", 390, 844),
    device("iphone-14-pro-max", "iPhone 14 Pro Max", 430, 932),
    device("pixel-7", "Pixel 7", 412, 915),
    device("samsung-galaxy-s8-plus", "Samsung Galaxy S8+", 360, 740),
    device("samsung-galaxy-s20-ultra", "Samsung Galaxy S20 Ultra", 412, 915),
    device("ipad-mini", "iPad Mini", 768, 1024),
    device("ipad-air", "iPad Air", 820, 1180),
    device("ipad-pro", "iPad Pro", 1024, 1366),
    device("surface-pro-7", "Surface Pro 7", 912, 1368),
    device("surface-duo", "Surface Duo", 540, 720),
    device("galaxy-z-fold-5", "Galaxy Z Fold 5", 344, 882),
    device("asus-zenbook-fold", "Asus Zenbook Fold", 853, 1280),
    device("samsung-galaxy-a51-71", "Samsung Galaxy A51/71", 412, 914),
    device("nest-hub", "Nest Hub", 1024, 600),
    device("nest-hub-max", "Nest Hub Max", 1280, 800),
];

/// A size of a page's own, in its points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u16,
    pub height: u16,
    /// Which of [`DEVICES`] it is, however it is held.
    #[serde(default, with = "by_id", skip_serializing_if = "Option::is_none")]
    pub device: Option<usize>,
}

impl Size {
    /// As near to these sides as a page can be.
    pub fn free(width: f32, height: f32) -> Self {
        let side = |it: f32| it.round().clamp(f32::from(SIDE.0), f32::from(SIDE.1)) as u16;
        let (width, height) = (side(width), side(height));
        let most = (AREA / u32::from(width)).min(u32::from(SIDE.1)) as u16;
        Self { width, height: height.min(most), device: None }
    }

    pub fn of(device: usize) -> Option<Self> {
        let it = DEVICES.get(device)?;
        Some(Self { width: it.width, height: it.height, device: Some(device) })
    }

    pub fn side(self, side: Side) -> u16 {
        match side {
            Side::Width => self.width,
            Side::Height => self.height,
        }
    }

    pub fn turned(self) -> Self {
        Self { width: self.height, height: self.width, ..self }
    }

    pub fn upright(self) -> bool {
        self.height >= self.width
    }

    /// With another side. The other one follows where the shape is kept. `None` for what no page can be.
    pub fn with(self, side: Side, points: u16, keeps_shape: bool) -> Option<Self> {
        if !(SIDE.0..=SIDE.1).contains(&points) {
            return None;
        }
        let (wide, high) = (f32::from(self.width), f32::from(self.height));
        let to = f32::from(points);
        let new = match (side, keeps_shape) {
            (Side::Width, false) => Self { width: points, device: None, ..self },
            (Side::Height, false) => Self { height: points, device: None, ..self },
            (Side::Width, true) => Self::free(to, to * high / wide),
            (Side::Height, true) => Self::free(to * wide / high, to),
        };
        (u32::from(new.width) * u32::from(new.height) <= AREA).then_some(new)
    }

    /// Grown by so many points, or shrunk. Where the shape is kept, the side that changes more leads.
    pub fn grown(self, (wider, higher): (f32, f32), keeps_shape: bool) -> Self {
        let (wide, high) = (f32::from(self.width), f32::from(self.height));
        let side = |it: f32| it.round().clamp(f32::from(SIDE.0), f32::from(SIDE.1)) as u16;
        let (width, height) = if keeps_shape {
            if (wider / wide).abs() >= (higher / high).abs() {
                shaped(wide + wider, wide / high)
            } else {
                let (height, width) = shaped(high + higher, high / wide);
                (width, height)
            }
        } else {
            let (width, height) = (side(wide + wider), side(high + higher));
            let most = |other: u16| (AREA / u32::from(other)).max(SIDE.0.into()) as u16;
            if wider.abs() >= higher.abs() {
                (width.min(most(height)), height)
            } else {
                (width, height.min(most(width)))
            }
        };
        let same = (width, height) == (self.width, self.height);
        Self { width, height, device: self.device.filter(|_| same) }
    }
}

/// The nearest a side can come to `wanted` and the other side to it, which is `shape` times shorter.
fn shaped(wanted: f32, shape: f32) -> (u16, u16) {
    let (least, most) = (f32::from(SIDE.0), f32::from(SIDE.1));
    let least = least.max(least * shape).ceil();
    let most = most.min(most * shape).min((AREA as f32 * shape).sqrt()).floor();
    let mut side = wanted.round().min(most).max(least);
    while side * (side / shape).round() > AREA as f32 && side > least {
        side -= 1.0;
    }
    (side as u16, (side / shape).round() as u16)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Width,
    Height,
}

/// Saves a device by its name, so that the list can grow in its middle.
mod by_id {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::DEVICES;

    pub fn serialize<S: Serializer>(device: &Option<usize>, to: S) -> Result<S::Ok, S::Error> {
        device.and_then(|it| DEVICES.get(it)).map(|it| it.id).serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<usize>, D::Error> {
        let id = Option::<String>::deserialize(from)?;
        Ok(id.and_then(|id| DEVICES.iter().position(|it| it.id == id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_stay_within_what_a_page_can_be() {
        let free = |width, height| {
            let it = Size::free(width, height);
            (it.width, it.height)
        };
        assert_eq!(free(100.4, 801.6), (240, 802));
        assert_eq!(free(9000.0, 9000.0), (3840, 2160));
        let phone = Size::of(0).unwrap();
        assert_eq!((phone.turned().width, phone.turned().device), (667, Some(0)));
        let wider = phone.with(Side::Width, 750, true).unwrap();
        assert_eq!((wider.width, wider.height, wider.device), (750, 1334, None));
        assert_eq!(phone.with(Side::Height, 700, false).map(|it| (it.width, it.height)), Some((375, 700)));
        assert_eq!(phone.with(Side::Height, 100, false), None);
        assert_eq!(Size::free(3840.0, 2160.0).with(Side::Height, 3000, false), None);
    }

    #[test]
    fn a_page_grows_and_may_keep_its_shape() {
        let phone = Size::of(0).unwrap();
        let sides = |it: Size| (it.width, it.height, it.device);
        assert_eq!(sides(phone.grown((25.0, 0.0), false)), (400, 667, None));
        assert_eq!(sides(phone.grown((0.2, 0.0), false)), (375, 667, Some(0)));
        assert_eq!(sides(phone.grown((-900.0, -900.0), false)), (240, 240, None));
        assert_eq!(sides(phone.grown((375.0, 0.0), true)), (750, 1334, None));
        assert_eq!(sides(phone.grown((5.0, 667.0), true)), (750, 1334, None));
        let large = Size::free(3840.0, 2160.0);
        assert_eq!(sides(large.grown((0.0, 500.0), false)), (3840, 2160, None));
        let kept = large.grown((0.0, 500.0), true);
        assert!(u32::from(kept.width) * u32::from(kept.height) <= AREA);
    }

    #[test]
    fn a_device_is_saved_by_its_name() {
        let saved = serde_json::to_string(&Size::of(4)).unwrap();
        assert_eq!(saved, r#"{"width":412,"height":915,"device":"pixel-7"}"#);
        assert_eq!(serde_json::from_str::<Option<Size>>(&saved).unwrap(), Size::of(4));
        let gone: Size = serde_json::from_str(r#"{"width":300,"height":300,"device":"gone"}"#).unwrap();
        assert_eq!(gone.device, None);
    }
}
