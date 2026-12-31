use objc2::rc::Retained;
use objc2::{ClassType, MainThreadOnly, sel};
use objc2_foundation::{NSArray, NSString};
use objc2_ui_kit::{
    NSLayoutConstraint, UIButton, UIButtonConfiguration, UIButtonType, UIControlEvents, UIImage,
    UIView,
};

const SIZE: f64 = 44.0;
const MARGIN: f64 = 12.0;

/// iOS's own close button, in glass from iOS 26.
#[derive(Default)]
pub struct CloseButton(Option<Retained<UIButton>>);

impl CloseButton {
    /// Whether that changed anything.
    pub fn show(&mut self, view: &UIView, shown: bool) -> bool {
        if shown == self.0.is_some() {
            return false;
        }
        match self.0.take() {
            Some(button) => button.removeFromSuperview(),
            None => self.0 = Some(add(view)),
        }
        true
    }
}

fn add(view: &UIView) -> Retained<UIButton> {
    let mtm = view.mtm();
    let button = UIButton::buttonWithType(UIButtonType::Close, mtm);
    if UIButtonConfiguration::class()
        .class_method(sel!(glassButtonConfiguration))
        .is_some()
    {
        let glass = UIButtonConfiguration::glassButtonConfiguration(mtm);
        glass.setImage(UIImage::systemImageNamed(&NSString::from_str("xmark")).as_deref());
        button.setConfiguration(Some(&glass));
    }
    unsafe {
        button.addTarget_action_forControlEvents(
            Some(view.as_ref()),
            sel!(closePicture:),
            UIControlEvents::TouchUpInside,
        );
    }
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    // To accessibility the view is one text field, and what's in it isn't there.
    view.superview()
        .as_deref()
        .unwrap_or(view)
        .addSubview(&button);
    let clear = view.safeAreaLayoutGuide();
    NSLayoutConstraint::activateConstraints(
        &NSArray::from_retained_slice(&[
            button
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&clear.leadingAnchor(), MARGIN),
            button
                .topAnchor()
                .constraintEqualToAnchor_constant(&clear.topAnchor(), MARGIN),
            button.widthAnchor().constraintEqualToConstant(SIZE),
            button.heightAnchor().constraintEqualToConstant(SIZE),
        ]),
        mtm,
    );
    button
}
