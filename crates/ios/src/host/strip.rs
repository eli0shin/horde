use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, sel};
use objc2_foundation::NSObjectProtocol;
use objc2_ui_kit::{
    UIEdgeInsets, UIRectEdge, UITraitEnvironment, UIUserInterfaceLayoutDirection, UIView,
};

use herdr_frontend::mobile::strip::{COLUMN, Reported};
use herdr_frontend::mobile::{Side, Strip};
use herdr_frontend::view::top_bar::BAR;

const LEADING: isize = 1;
const TRAILING: isize = 2;

pub fn insets(i: UIEdgeInsets) -> [f32; 4] {
    [i.top as f32, i.right as f32, i.bottom as f32, i.left as f32]
}

/// Where the phone keeps its clock and battery, on iOS 27.1 and later.
pub fn of(view: &UIView) -> Option<Strip> {
    let region = AnyClass::get(c"UIViewLayoutRegion")?;
    let traits = view.traitCollection();
    if region
        .class_method(sel!(layoutRegionForBarOnEdge:extent:))
        .is_none()
        || !traits.respondsToSelector(sel!(verticalBarEdge))
    {
        return None;
    }
    let edge: isize = unsafe { msg_send![&*traits, verticalBarEdge] };
    let flipped =
        view.effectiveUserInterfaceLayoutDirection() == UIUserInterfaceLayoutDirection::RightToLeft;
    let side = match (edge, flipped) {
        (LEADING, false) | (TRAILING, true) => Some(Side::Left),
        (TRAILING, false) | (LEADING, true) => Some(Side::Right),
        _ => None,
    };
    let bar = |edge: UIRectEdge, extent: f32| {
        let place: Retained<AnyObject> =
            unsafe { msg_send![region, layoutRegionForBarOnEdge: edge, extent: f64::from(extent)] };
        insets(unsafe { msg_send![view, edgeInsetsForLayoutRegion: &*place] })
    };
    let side_edge = match side {
        Some(Side::Left) => UIRectEdge::Left,
        _ => UIRectEdge::Right,
    };
    Strip::of(&Reported {
        safe: insets(view.safeAreaInsets()),
        side,
        side_bar: bar(side_edge, COLUMN),
        top_bar: bar(UIRectEdge::Top, BAR),
    })
}
