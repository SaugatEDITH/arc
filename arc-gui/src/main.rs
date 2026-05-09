mod window;

use gtk4::prelude::*;
use gtk4::gdk::Display;
use gtk4::{Application, CssProvider};
use libadwaita as adw;

const APP_ID: &str = "io.github.arc";

fn main() {
    adw::init().expect("Failed to initialise libadwaita");

    let app = Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(|app| {
        // Load custom CSS
        let provider = CssProvider::new();
        provider.load_from_data(
            "
            .success {
                color: #2ec27e;
            }
            progressbar.success trough progress {
                background-color: #2ec27e;
            }
            "
        );
        gtk4::style_context_add_provider_for_display(
            &Display::default().expect("Could not get default display"),
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        window::build_ui(app);
    });
    std::process::exit(app.run().into());
}
