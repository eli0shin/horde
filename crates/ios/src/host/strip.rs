use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadOnly, msg_send, sel};
use objc2_foundation::NSObjectProtocol;
use objc2_ui_kit::{
    UICornerConfiguration, UICornerRadius, UIEdgeInsets, UIRectCorner, UIRectEdge,
    UITraitEnvironment, UIUserInterfaceLayoutDirection, UIView, UIViewAutoresizing,
};

use herdr_frontend::mobile::strip::{COLUMN, Reported};
use herdr_frontend::mobile::{Side, Strip};
use herdr_frontend::view::top_bar::BAR;

const LEADING: isize = 1;
const TRAILING: isize = 2;

pub fn insets(i: UIEdgeInsets) -> [f32; 4] {
    [i.top as f32, i.right as f32, i.bottom as f32, i.left as f32]
}

/// A view over all of `view` that shows nothing and takes the screen's own corners, from iOS 26.
pub fn corners(view: &UIView) -> Option<Retained<UIView>> {
    AnyClass::get(c"UICornerConfiguration")?;
    let corners = UIView::initWithFrame(UIView::alloc(view.mtm()), view.bounds());
    corners.setAutoresizingMask(
        UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight,
    );
    corners.setHidden(true);
    corners.setCornerConfiguration(&UICornerConfiguration::configurationWithRadius(
        &UICornerRadius::containerConcentricRadius(),
    ));
    view.addSubview(&corners);
    Some(corners)
}

/// Where the phone keeps its clock and battery, on iOS 27.1 and later.
pub fn of(view: &UIView, corners: Option<&UIView>) -> Option<Strip> {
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
        corners: corners.map_or([0.0; 4], |corners| {
            [
                UIRectCorner::TopLeft,
                UIRectCorner::TopRight,
                UIRectCorner::BottomRight,
                UIRectCorner::BottomLeft,
            ]
            .map(|corner| corners.effectiveRadiusForCorner(corner) as f32)
        }),
    })
}
