//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use smooth_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

/// Time between two known places of something on its way.
pub const STEP: Duration = Duration::from_millis(16);

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    fn new(win: HWND) -> Option<Tree> {
        unsafe {
            (|| -> Result<Tree> {
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                let _target = dev.CreateTargetForHwnd(win, true)?;
                let host = dev.CreateVisual()?;
                _target.SetRoot(&host)?;
                Ok(Tree { dev, host, _target })
            })()
            .ok()
        }
    }
    fn valid(&self) -> bool {
        unsafe {
            match self.dev.cast::<IDCompositionDevice>() {
                Ok(d) => d.CheckDeviceState().is_ok_and(|ok| ok.as_bool()),
                Err(_) => true,
            }
        }
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// The last list applied on the current tree, including windows DWM refused to register.
    wanted: Vec<(isize, Rect)>,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    /// Of the window it shows.
    size: (f32, f32),
    /// How wide Windows has drawn it.
    drawn: f32,
    id: isize,
    /// Only with rounded corners.
    page: Option<(IDCompositionVisual2, IDCompositionRectangleClip)>,
}

/// Where a picture of that size goes inside its place.
fn fit(at: Rect, (w, h): (f32, f32)) -> Rect {
    let k = (at.w / w).min(at.h / h).min(1.0);
    let q = at.center((w * k).round().max(1.0), (h * k).round().max(1.0));
    rect(q.x.round(), q.y.round(), q.w, q.h)
}

#[derive(Debug, PartialEq)]
enum Recovery {
    /// Committed cleanly, or nothing needed DirectComposition.
    Done,
    /// Device failed on first try: drop it, build a fresh one, and try rounded thumbnails again.
    Rebuild,
    /// Still failing after a rebuild: drop it and fall back to plain DWM thumbnails.
    Plain,
}

fn after_commit(ok: bool, rebuilt: bool) -> Recovery {
    if ok {
        Recovery::Done
    } else if !rebuilt {
        Recovery::Rebuild
    } else {
        Recovery::Plain
    }
}

fn settled(tree_valid: bool, wanted: &[(isize, Rect)], list: &[(isize, Rect)]) -> bool {
    tree_valid && wanted == list
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], wanted: vec![] }
    }
    /// Whether the composition device, if created, is still valid.
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    fn tree(&mut self) -> Option<&Tree> {
        if !self.healthy() {
            self.tree = None;
        }
        if self.tree.is_none() {
            self.tree = Tree::new(self.win);
        }
        self.tree.as_ref()
    }
    /// Whether this exact list has already been applied on a healthy device.
    pub fn shows(&self, list: &[(isize, Rect)]) -> bool {
        settled(self.healthy(), &self.wanted, list)
    }
    /// Drop the composition device so the next preview builds a fresh one after a display or DWM reset.
    pub fn recover(&mut self) {
        self.clear();
        self.tree = None;
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    /// `drift`: how far from there they still are, now and after every `STEP`, when what they lie on is moving.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32, drift: &[(f32, f32)]) {
        if !self.healthy() {
            self.recover();
        }
        if self.wanted == list {
            return;
        }
        self.apply(list, radius, true);
        self.travel(drift);
        let mut rebuilt = false;
        loop {
            let ok = self.tree.as_ref().is_none_or(|t| unsafe { t.dev.Commit() }.is_ok());
            match after_commit(ok, rebuilt) {
                Recovery::Done => break,
                Recovery::Rebuild => {
                    rebuilt = true;
                    self.recover();
                    self.apply(list, radius, true);
                }
                Recovery::Plain => {
                    self.recover();
                    self.apply(list, radius, false);
                    break;
                }
            }
        }
        self.wanted.clear();
        self.wanted.extend_from_slice(list);
    }
    fn apply(&mut self, list: &[(isize, Rect)], radius: f32, rounded: bool) {
        let mut old = std::mem::take(&mut self.shown);
        for (source, at) in list {
            // Starting over makes it blink, so one that is there already is moved.
            let pic = match old.iter().position(|p| p.source == *source) {
                Some(i) => Some(old.remove(i).moved(*at, radius)),
                None => self.add(*source, *at, radius, rounded),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
    }
    /// Let the pictures come from where they are to their places, along with what they lie on.
    fn travel(&self, drift: &[(f32, f32)]) {
        let Some(t) = &self.tree else { return };
        let way = |of: fn(&(f32, f32)) -> f32| -> Option<IDCompositionAnimation> {
            let v: Vec<f32> = drift.iter().map(of).chain([0.0]).collect();
            if v.iter().all(|d| d.abs() < 0.5) {
                return None;
            }
            let step = STEP.as_secs_f32();
            unsafe {
                let a = t.dev.CreateAnimation().ok()?;
                for (i, w) in v.windows(2).enumerate() {
                    a.AddCubic((i as f32 * step) as f64, w[0], (w[1] - w[0]) / step, 0.0, 0.0).ok()?;
                }
                a.End(((v.len() - 1) as f32 * step) as f64, 0.0).ok()?;
                Some(a)
            }
        };
        let (x, y) = (way(|d| d.0), way(|d| d.1));
        for (page, _) in self.shown.iter().filter_map(|p| p.page.as_ref()) {
            unsafe {
                let _ = match &x {
                    Some(a) => page.SetOffsetX(a),
                    None => page.SetOffsetX2(0.0),
                };
                let _ = match &y {
                    Some(a) => page.SetOffsetY(a),
                    None => page.SetOffsetY2(0.0),
                };
            }
        }
    }
    /// Those of these windows that are on show.
    pub fn among(&self, list: &[(isize, Rect)]) -> Vec<(isize, Rect)> {
        list.iter().filter(|l| self.shown.iter().any(|p| p.source == l.0)).copied().collect()
    }
    pub fn clear(&mut self) {
        self.wanted.clear();
        if self.shown.is_empty() {
            if !self.healthy() {
                self.tree = None;
            }
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        if let Some(t) = &self.tree {
            if !t.valid() || unsafe { t.dev.Commit() }.is_err() {
                self.tree = None;
            }
        }
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some((v, _)), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32, rounded: bool) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let q = fit(at, (w, h));
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if rounded {
                if let (Some(f), Some(t)) = (shared(), self.tree()) {
                    const ENABLE_3D: u32 = 0x400_0000;
                    // Windows makes it small. Shrunk by the compositor, text loses whole rows of pixels.
                    let p = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                        rcDestination: RECT { left: 0, top: 0, right: q.w as i32, bottom: q.h as i32 },
                        rcSource: whole,
                        opacity: 255,
                        fVisible: true.into(),
                        ..Default::default()
                    };
                    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                    if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                        let v = IUnknown::from_raw(v);
                        if let Ok(page) = place(t, &v, q, radius) {
                            let _ = DwmUnregisterThumbnail(plain);
                            return Some(Pic { source: src, at, fills: q, size: (w, h), drawn: q.w, id, page: Some(page) });
                        }
                        let _ = DwmUnregisterThumbnail(id);
                    }
                }
            }
            let p = Pic { source: src, at, fills: q, size: (w, h), drawn: q.w, id: plain, page: None };
            p.put();
            Some(p)
        }
    }
}

impl Pic {
    /// 1 until its place has become another size.
    fn k(&self) -> f32 {
        self.fills.w / self.drawn
    }
    fn moved(mut self, at: Rect, radius: f32) -> Pic {
        // Rounding to whole pixels may have changed its size by one.
        if (self.at.w - at.w).abs() < 1.5 && (self.at.h - at.h).abs() < 1.5 {
            let q = at.center(self.fills.w, self.fills.h);
            // Between two pixels it would be blurred.
            self.fills = rect(q.x.round(), q.y.round(), q.w, q.h);
        } else {
            self.fills = fit(at, self.size);
            if let Some((_, clip)) = &self.page {
                let _ = round(clip, radius / self.k());
            }
        }
        self.at = at;
        self.put();
        self
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some((v, _)) => v.SetTransform2(&Matrix3x2 { M11: self.k(), M12: 0.0, M21: 0.0, M22: self.k(), M31: q.x, M32: q.y }),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
}

fn round(clip: &IDCompositionRectangleClip, q: f32) -> Result<()> {
    unsafe {
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)
    }
}

fn place(t: &Tree, v: &IUnknown, at: Rect, radius: f32) -> Result<(IDCompositionVisual2, IDCompositionRectangleClip)> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(at.w)?;
        clip.SetBottom2(at.h)?;
        round(&clip, radius)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2::translation(at.x, at.y))?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok((page, clip))
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_failure_rebuilds_once_then_falls_back_to_plain() {
        assert_eq!(after_commit(true, false), Recovery::Done);
        assert_eq!(after_commit(true, true), Recovery::Done);
        assert_eq!(after_commit(false, false), Recovery::Rebuild);
        assert_eq!(after_commit(false, true), Recovery::Plain);
    }

    #[test]
    fn a_picture_keeps_its_shape_in_any_place() {
        assert_eq!(fit(rect(10.0, 20.0, 160.0, 90.0), (1600.0, 1200.0)), rect(30.0, 20.0, 120.0, 90.0));
        // A small window is not blown up.
        assert_eq!(fit(rect(0.0, 0.0, 200.0, 100.0), (100.0, 50.0)), rect(50.0, 25.0, 100.0, 50.0));
    }

    #[test]
    fn settled_list_requires_a_healthy_device_and_matching_targets() {
        let a = [(1, rect(0.0, 0.0, 100.0, 60.0))];
        let b = [(2, rect(0.0, 0.0, 100.0, 60.0))];
        assert!(settled(true, &a, &a));
        assert!(!settled(false, &a, &a), "a lost device must rebuild even for the same list");
        assert!(!settled(true, &a, &b));
        assert!(!settled(true, &[], &a));
    }
}
