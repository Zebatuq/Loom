use super::{super::{glass::loom_glass_supported, image_cache::premultiplied}, emoji};
use gpui::{Bounds, Corners, DevicePixels, FontId, GlyphId, Pixels, Point, RenderGlyphParams, RenderImage, Result, Window, point, px, size};
use std::{array::from_fn, cell::RefCell, collections::HashMap, sync::Arc};

const LARGEST_STRETCH: f32 = 1.02;
const LARGEST_SIDE: f32 = 192.;
const LEVELS: usize = 3;
const GAP: usize = 2;
const NEW_IN_A_FRAME: usize = 4;
const MAX_BYTES: usize = 8 << 20;
const IDLE_FRAMES: u32 = 30;
const SPARE_FRAMES: u32 = 1200;

struct Zoomed {
    origin: Point<DevicePixels>,
    side: [usize; 2],
    picture: Option<Arc<RenderImage>>,
    idle: u32,
}

#[derive(Default)]
struct Pictures {
    kept: HashMap<RenderGlyphParams, Zoomed>,
    new: usize,
    is_full: bool,
}

thread_local! {
    static PICTURES: RefCell<Pictures> = RefCell::default();
}

impl Zoomed {
    fn draw(params: &RenderGlyphParams) -> Option<Self> {
        let (place, pixels) = emoji(params)?;
        let [across, down] = [place.size.width.0 as usize, place.size.height.0 as usize];
        let side = [across, down].map(|length| length.next_multiple_of(1 << (LEVELS - 1)).max(4 * GAP));
        if pixels.is_empty() {
            return Some(Self { origin: place.origin, side, picture: None, idle: 0 });
        }
        let ([width, height], rows) = (side, rows(side));
        let mut sheet = vec![[0; 4]; width * rows];
        for (from, to) in pixels.as_chunks::<4>().0.chunks_exact(across).zip(sheet.chunks_exact_mut(width)) {
            to[..across].copy_from_slice(from);
        }
        for level in 1..LEVELS {
            let ([left, top], [x0, y0]) = (corner(side, level - 1), corner(side, level));
            for (x, y) in (0..height >> level).flat_map(|y| (0..width >> level).map(move |x| (x, y))) {
                let at = (top + 2 * y) * width + left + 2 * x;
                let four = [at, at + 1, at + width, at + width + 1].map(|at| sheet[at]);
                sheet[(y0 + y) * width + x0 + x] = from_fn(|part| (four.iter().map(|pixel: &[u8; 4]| u16::from(pixel[part])).sum::<u16>() + 2).div_euclid(4) as u8);
            }
        }
        Some(Self { origin: place.origin, side, picture: Some(premultiplied(width as u32, rows as u32, sheet.into_flattened())?), idle: 0 })
    }

    fn bytes(&self) -> usize {
        self.picture.as_ref().and_then(|picture| picture.as_bytes(0)).map_or(0, <[u8]>::len)
    }
}

fn corner([width, height]: [usize; 2], level: usize) -> [usize; 2] {
    [(1..level).map(|before| (width >> before) + GAP).sum(), if level > 0 { height + GAP } else { 0 }]
}

fn rows([_, height]: [usize; 2]) -> usize {
    height + GAP + height / 2
}

impl Pictures {
    fn bytes(&self) -> usize {
        self.kept.values().map(Zoomed::bytes).sum()
    }

    fn keep(&mut self, params: &RenderGlyphParams) -> Option<&Zoomed> {
        if !self.kept.contains_key(params) {
            if self.is_full || self.new == NEW_IN_A_FRAME {
                return None;
            }
            let zoomed = Zoomed::draw(params)?;
            self.new += 1;
            self.is_full = self.bytes() + zoomed.bytes() > MAX_BYTES;
            if self.is_full {
                return None;
            }
            self.kept.insert(params.clone(), zoomed);
        }
        let zoomed = self.kept.get_mut(params)?;
        zoomed.idle = 0;
        Some(zoomed)
    }

    fn sweep(&mut self, mut retire: impl FnMut(Arc<RenderImage>)) {
        self.new = 0;
        let (before, most) = (self.kept.len(), if self.is_full { IDLE_FRAMES } else { SPARE_FRAMES });
        self.kept.retain(|_, zoomed| {
            zoomed.idle += 1;
            let stays = zoomed.idle <= most;
            if !stays {
                zoomed.picture.take().into_iter().for_each(&mut retire);
            }
            stays
        });
        self.is_full &= self.kept.len() == before;
    }
}

fn level(scale: f32) -> (f32, usize) {
    let steps = (scale / LARGEST_STRETCH).log2().ceil();
    (steps.max(0.).exp2(), ((-steps).max(0.) as usize).min(LEVELS - 1))
}

pub(super) fn paint(origin: Point<Pixels>, font_id: FontId, glyph_id: GlyphId, font_size: f32, scale: f32, window: &mut Window) -> Result<bool> {
    let (device, (drawn, level)) = (window.scale_factor(), level(scale));
    let side = font_size * drawn;
    if !(loom_glass_supported() && side > 0. && side * device <= LARGEST_SIDE) {
        return Ok(false);
    }
    let params = RenderGlyphParams { font_id, glyph_id, font_size: px(side), subpixel_variant: Point::default(), scale_factor: device, is_emoji: true, subpixel_rendering: false, dilation: 0 };
    let kept = PICTURES.with_borrow_mut(|pictures| pictures.keep(&params).map(|zoomed| (zoomed.origin, zoomed.side, zoomed.picture.clone())));
    let Some((offset, side, picture)) = kept else { return Ok(false) };
    let Some(picture) = picture else { return Ok(true) };
    let ratio = scale / drawn;
    let at = [(origin.x, offset.x), (origin.y, offset.y)].map(|(origin, offset)| (f32::from(origin) * device + offset.0 as f32 * ratio).round());
    let shown = side.map(|length| (length as f32 * ratio).round().max(1.));
    let stretch: [f32; 2] = from_fn(|axis| shown[axis] / (side[axis] >> level) as f32);
    let place = |[x, y]: [f32; 2], [width, height]: [f32; 2]| Bounds::new(point(px(x / device), px(y / device)), size(px(width / device), px(height / device)));
    let corner = corner(side, level);
    let sheet = place(from_fn(|axis| at[axis] - corner[axis] as f32 * stretch[axis]), [side[0] as f32 * stretch[0], rows(side) as f32 * stretch[1]]);
    window.paint_image(place(at, shown), sheet, Corners::default(), picture, 0, false)?;
    Ok(true)
}

pub(in crate::desktop) fn sweep(retire: impl FnMut(Arc<RenderImage>)) {
    PICTURES.with_borrow_mut(|pictures| pictures.sweep(retire));
}

pub(super) fn reset() {
    PICTURES.take();
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::*;
    use crate::desktop::text;
    use gpui::{App, AppContext, Context, IntoElement, Render, Styled, TestAppContext, canvas};

    struct Emoji(f32, f32, bool);

    impl Render for Emoji {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let Emoji(side, scale, zooms) = *self;
            let paint = move |_, _, window: &mut Window, cx: &mut App| {
                text::install(window.text_system().clone());
                for (line, letters) in [c"\u{1f44b}", c"\u{1f600}\u{1f525}\u{1f44b}\u{1f60d}\u{1f389}\u{1f44d}"].into_iter().enumerate() {
                    text::loom_text_begin();
                    text::loom_text_span(letters.into(), c".SystemUIFont".into(), side, 400., 0, 0xff, 0., 0.);
                    text::loom_text_line(0, u32::MAX, false, 0, 0);
                    let id = text::loom_text_end();
                    text::block(id).unwrap().paint(0, 4., side * 5. / 3. * (line + 1) as f32, scale, zooms, 1., None, window, cx);
                    text::loom_text_free(id);
                }
            };
            canvas(|_, _, _| {}, paint).size_full()
        }
    }

    struct Frame {
        shown: Vec<u8>,
        pictures: HashMap<RenderGlyphParams, Option<Arc<RenderImage>>>,
    }

    fn frames(steps: &[(f32, bool)]) -> Vec<Frame> {
        frames_of(24., steps)
    }

    fn frames_of(side: f32, steps: &[(f32, bool)]) -> Vec<Frame> {
        text::reset();
        let system = gpui_platform::current_text_system();
        text::install_platform(system.clone());
        let mut cx = TestAppContext::builder().with_text_system(system).with_renderer_factory(gpui_platform::current_headless_renderer).build();
        let window = cx.open_headless_window(size(px(11. * side), px(4. * side)), |_, cx| cx.new(|_| Emoji(side, 1., false))).unwrap();
        steps.iter().map(|&(scale, zooms)| {
            cx.update_window(window.into(), |view, window, cx| {
                sweep(|picture| cx.drop_image(picture, Some(window)));
                view.downcast::<Emoji>().unwrap().update(cx, |view, cx| {
                    *view = Emoji(side, scale, zooms);
                    cx.notify();
                });
                window.draw(cx).clear(cx);
            }).unwrap();
            let pictures = PICTURES.with_borrow(|pictures| pictures.kept.iter().map(|(params, zoomed)| (params.clone(), zoomed.picture.clone())).collect());
            Frame { shown: cx.capture_screenshot(window.into()).unwrap().into_bytes(), pictures }
        }).collect()
    }

    fn ink(shown: &[u8]) -> usize {
        shown.chunks(4).filter(|pixel| *pixel != &shown[..4]).count()
    }

    fn apart(one: &[u8], other: &[u8]) -> usize {
        one.iter().zip(other).map(|(a, b)| usize::from(a.abs_diff(*b))).sum()
    }

    fn moved(shown: &[u8], pixels: usize) -> usize {
        let mut aside = shown.to_vec();
        aside.rotate_right(4 * pixels);
        apart(&aside, shown)
    }

    #[test]
    fn a_growing_emoji_is_drawn_once() {
        let growth: Vec<_> = (0..=36).map(|step| (0.1 + step as f32 / 40., true)).collect();
        let shown = frames(&growth);
        assert!(shown.windows(2).filter(|pair| pair[0].shown != pair[1].shown).count() > 30, "the emoji grows");
        assert_eq!([shown[0].pictures.len(), shown[1].pictures.len()], [NEW_IN_A_FRAME, 6]);
        assert!(shown[0].pictures.iter().all(|(params, picture)| shown[1].pictures.get(params) == Some(picture)));
        assert!(shown[1..].iter().all(|frame| frame.pictures == shown[1].pictures));
    }

    #[test]
    fn the_emoji_that_get_no_picture_yet_are_shown_too() {
        let [exact, first, second] = <[Frame; 3]>::try_from(frames_of(96., &[(0.7, false), (0.7, true), (0.7, true)])).ok().unwrap();
        assert_eq!([&exact, &first, &second].map(|frame| frame.pictures.len()), [0, NEW_IN_A_FRAME, 6]);
        assert!(first.shown != second.shown, "the pictures are what the frame shows");
        for frame in [first, second] {
            assert!(apart(&frame.shown, &exact.shown) < moved(&exact.shown, 1));
            assert!(ink(&frame.shown).abs_diff(ink(&exact.shown)) < ink(&exact.shown) / 12);
        }
    }

    #[test]
    fn an_emoji_at_rest_looks_the_same_after_it_grew() {
        let rest = frames(&[(1., false)]).remove(0);
        let grown = frames(&[(0.3, true), (0.7, true), (0.98, true), (1., false)]).remove(3);
        assert!(ink(&rest.shown) > 0 && rest.pictures.is_empty());
        assert!(grown.shown == rest.shown);
    }

    #[test]
    fn a_growing_emoji_looks_like_one_drawn_at_its_size() {
        let (mut all, mut one_pixel) = (0, 0);
        for (side, scale) in [0.25, 0.3, 0.4, 0.5, 0.52, 0.6, 0.7, 0.8, 0.9, 0.975, 1.].map(|scale| (96., scale)).into_iter().chain([(24., 1.3)]) {
            let [exact, _, scaled] = <[Frame; 3]>::try_from(frames_of(side, &[(scale, false), (scale, true), (scale, true)])).ok().unwrap();
            assert_eq!([exact.pictures.len(), scaled.pictures.len()], [0, 6]);
            let off = apart(&scaled.shown, &exact.shown);
            assert!(off < moved(&exact.shown, 3), "{scale}");
            (all, one_pixel) = (all + off, one_pixel + moved(&exact.shown, 1));
        }
        assert!(all < one_pixel);
    }

    #[test]
    fn a_large_emoji_is_drawn_as_before() {
        let large = frames(&[(9., true)]).remove(0);
        assert!(ink(&large.shown) > 0 && large.pictures.is_empty());
    }

    #[test]
    fn pictures_are_drawn_a_few_in_a_frame_stay_under_the_limit_and_are_given_back() {
        let shown = frames(&[(0.7, true)]).remove(0);
        let known = shown.pictures.keys().next().unwrap().clone();
        PICTURES.with_borrow_mut(|pictures| {
            pictures.kept.clear();
            let (mut given, mut frames) = (0, 0);
            let sizes: Vec<_> = (0..200).map(|step| RenderGlyphParams { font_size: px(80. + step as f32 / 8.), ..known.clone() }).collect();
            while !pictures.is_full && frames < sizes.len() {
                pictures.sweep(|_| given += 1);
                let before = pictures.kept.len();
                for params in &sizes {
                    pictures.keep(params);
                }
                assert!(pictures.kept.len() <= before + NEW_IN_A_FRAME && pictures.bytes() <= MAX_BYTES);
                frames += 1;
            }
            let most = pictures.kept.len();
            assert!(pictures.is_full && given == 0 && frames > 1 && most < sizes.len());
            for _ in 0..IDLE_FRAMES {
                pictures.sweep(|_| given += 1);
                assert!(pictures.keep(&sizes[199]).is_none() && pictures.new == 0);
            }
            pictures.sweep(|_| given += 1);
            assert!(pictures.keep(&sizes[199]).is_some());
            assert_eq!((given, pictures.kept.len()), (most, 1));
            (0..=SPARE_FRAMES).for_each(|_| pictures.sweep(|_| given += 1));
            assert_eq!((given, pictures.kept.len()), (most + 1, 0));
        });
    }

    #[test]
    fn a_closed_surface_keeps_no_pictures() {
        assert_eq!(frames(&[(0.7, true)])[0].pictures.len(), NEW_IN_A_FRAME);
        text::reset();
        assert!(PICTURES.with_borrow(|pictures| pictures.kept.is_empty()));
    }
}
