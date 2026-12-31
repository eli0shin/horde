use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_ui_kit::{UITextLoupeSession, UIView};

/// iOS's own magnifier.
#[derive(Default)]
pub struct Loupe(Option<Retained<UITextLoupeSession>>);

impl Loupe {
    /// Magnifies the text at `end`, in `view`'s points, or goes away without one.
    pub fn follow(&mut self, view: &UIView, end: Option<CGRect>) {
        let Some(end) = end else {
            if let Some(session) = self.0.take() {
                session.invalidate();
            }
            return;
        };
        let at = CGPoint::new(
            end.origin.x + end.size.width / 2.0,
            end.origin.y + end.size.height / 2.0,
        );
        if self.0.is_none() {
            self.0 = UITextLoupeSession::beginLoupeSessionAtPoint_fromSelectionWidgetView_inView(
                at, None, view,
            );
        }
        if let Some(session) = &self.0 {
            session.moveToPoint_withCaretRect_trackingCaret(at, end, true);
        }
    }
}
