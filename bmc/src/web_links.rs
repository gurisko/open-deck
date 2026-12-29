//! The web app's paths that the device hands out, such as in a QR code on its screen.
//! The web app routes each one; a test on either side pins the same path.

use crate::scene::WidgetId;

/// The short path to the settings of the placed widget `widget_id`.
#[must_use]
pub(crate) fn widget_setup_path(widget_id: WidgetId) -> String {
    format!("/w/{widget_id}")
}

#[cfg(test)]
mod tests {
    use uuid::uuid;

    use super::widget_setup_path;

    /// `frontend/src/pages/widgets/WidgetSetupLink.spec.tsx` pins the same path.
    #[test]
    fn a_widget_setup_path_names_the_placed_widget() {
        let widget_id = uuid!("0b6f3c52-9d1e-4f7a-8c2b-5e4d3a2f1b0c").into();
        assert_eq!(
            widget_setup_path(widget_id),
            "/w/0b6f3c52-9d1e-4f7a-8c2b-5e4d3a2f1b0c"
        );
    }
}
