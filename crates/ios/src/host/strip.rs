use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadOnly, msg_send, sel};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSObjectProtocol};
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

/// How far the hinge's top edge is from the bottom of `view`, while an iPhone Duo is half folded with
/// the hinge across it, on iOS 27.1 and later.
pub fn hinge(view: &UIView) -> Option<f32> {
    let kinds = AnyClass::get(c"UIViewReservedRegionKind")?;
    if !view.respondsToSelector(sel!(reservedRegionsOfKind:)) {
        return None;
    }
    let kind: Retained<AnyObject> = unsafe { msg_send![kinds, divisionRegionKind] };
    let regions: Retained<NSArray<AnyObject>> =
        unsafe { msg_send![view, reservedRegionsOfKind: &*kind] };
    regions.iter().find_map(|region| {
        let active: bool = unsafe { msg_send![&*region, isActive] };
        let frame: CGRect = unsafe { msg_send![&*region, frame] };
        let across = frame.size.width > frame.size.height;
        (active && across).then(|| (view.bounds().size.height - frame.origin.y) as f32)
    })
}

/// A view that shows nothing and moves with the on-screen keyboard, so `view` is laid out again when
/// the keyboard moves and iOS posts nothing, as it can when an iPhone Duo folds.
pub fn follow_keyboard(view: &UIView) {
    let follower = UIView::initWithFrame(UIView::alloc(view.mtm()), CGRect::default());
    follower.setHidden(true);
    follower.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.addSubview(&follower);
    let guide = view.keyboardLayoutGuide();
    let top = follower
        .topAnchor()
        .constraintEqualToAnchor(&guide.topAnchor());
    top.setActive(true);
}

/// What the keyboard covers of `view`, by the guide that moves with it. The guide rests on the safe
/// area with the keyboard away, and then says nothing.
pub fn keyboard(view: &UIView) -> Option<f32> {
    let covers = view.bounds().size.height - view.keyboardLayoutGuide().layoutFrame().origin.y;
    (covers > view.safeAreaInsets().bottom + 1.0).then_some(covers as f32)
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
