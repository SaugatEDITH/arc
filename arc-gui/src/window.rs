use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use glib::clone;
use gtk4::gdk;
use gtk4::gio::{self, prelude::*};
use gtk4::prelude::*;
use gtk4::{
    ActionBar, Application, ApplicationWindow, Box as GBox, Button,
    DropTarget, FileDialog, FileFilter,
    HeaderBar, Image, Label, ListBox, ListBoxRow, Orientation,
    ScrolledWindow, Stack, Entry, PasswordEntry, DropDown,
    StringList, Window, ProgressBar, SelectionMode, CheckButton,
    SearchEntry, ToggleButton, Revealer, Separator
};
use libadwaita as adw;
use adw::{StatusPage, Toast, ToastOverlay};
use adw::prelude::*;

use arc_core::{
    compress, detect_format, extract, list_archive, extract_file,
    CompressOptions, ExtractOptions, ExtractFileOptions, Format, ProgressEvent, ArchiveEntry
};

// ─────────────────────────────────────────────────────────────

pub fn build_ui(app: &Application) {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Arc")
        .default_width(760)
        .default_height(520)
        .build();

    let toast_overlay = ToastOverlay::new();
    let root = GBox::new(Orientation::Vertical, 0);

    let header     = HeaderBar::new();
    let back_btn   = Button::from_icon_name("go-previous-symbolic");
    let open_btn   = Button::with_label("Open");
    let new_btn    = Button::with_label("New Archive");
    let info_btn   = ToggleButton::builder().icon_name("info-symbolic").build();
    let search_entry = SearchEntry::new();
    search_entry.set_visible(false);
    search_entry.set_width_request(250);
    
    back_btn.set_visible(false);
    info_btn.set_visible(false);
    open_btn.add_css_class("suggested-action");
    
    header.pack_start(&back_btn);
    header.pack_start(&open_btn);
    header.set_title_widget(Some(&search_entry));
    header.pack_end(&info_btn);
    header.pack_end(&new_btn);
    window.set_titlebar(Some(&header));

    let status = StatusPage::builder()
        .title("Drop an archive here")
        .description("or click Open to browse")
        .icon_name("package-x-generic")
        .build();

    let recent_mgr = gtk4::RecentManager::default();
    let mut recent_items = Vec::new();
    for item in recent_mgr.items() {
        if item.has_application("arc-gui") || item.has_group("Archives") || item.mime_type().starts_with("application/x-") || item.mime_type().starts_with("application/zip") {
            let uri = item.uri();
            if uri.starts_with("file://") {
                if let Some(path) = gio::File::for_uri(&uri).path() {
                    if path.exists() {
                        recent_items.push((path, item.modified()));
                    }
                }
            }
        }
    }
    
    // Fallback if the user hasn't registered 'arc-gui' as the app: grab recent archives generically
    if recent_items.is_empty() {
        for item in recent_mgr.items() {
            if item.mime_type().contains("tar") || item.mime_type().contains("zip") || item.mime_type().contains("compressed") || item.mime_type().contains("archive") {
                let uri = item.uri();
                if let Some(path) = gio::File::for_uri(&uri).path() {
                    if path.exists() {
                        recent_items.push((path, item.modified()));
                    }
                }
            }
        }
    }

    recent_items.sort_by(|a, b| b.1.cmp(&a.1));
    recent_items.dedup_by(|a, b| a.0 == b.0);
    recent_items.truncate(8); // Show up to 8 recent archives

    let empty_view = GBox::new(Orientation::Vertical, 0);
    empty_view.set_valign(gtk4::Align::Center);
    empty_view.set_halign(gtk4::Align::Center);
    empty_view.append(&status);

    let recent_list = ListBox::new();
    recent_list.add_css_class("boxed-list");
    recent_list.set_width_request(400);
    recent_list.set_margin_bottom(32);
    
    if !recent_items.is_empty() {
        let recent_lbl = Label::builder().label("<b>Recent Archives</b>").use_markup(true).halign(gtk4::Align::Start).build();
        recent_lbl.set_margin_bottom(12);
        recent_lbl.add_css_class("title-4");
        let recent_box = GBox::new(Orientation::Vertical, 0);
        recent_box.append(&recent_lbl);
        recent_box.append(&recent_list);
        empty_view.append(&recent_box);

        for (path, _) in recent_items {
            let row = ListBoxRow::new();
            let row_box = GBox::new(Orientation::Horizontal, 12);
            row_box.set_margin_top(8);
            row_box.set_margin_bottom(8);
            row_box.set_margin_start(12);
            row_box.set_margin_end(12);

            let (content_type, _) = gio::content_type_guess(Some(&path), &[]);
            let icon = Image::from_gicon(&gio::content_type_get_icon(&content_type));
            
            let name_lbl = Label::new(Some(&path.file_name().unwrap_or_default().to_string_lossy()));
            name_lbl.set_xalign(0.0);
            name_lbl.set_hexpand(true);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

            let path_lbl = Label::new(Some(&path.parent().unwrap_or(std::path::Path::new("")).to_string_lossy()));
            path_lbl.add_css_class("dim-label");
            path_lbl.set_xalign(1.0);
            path_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
            path_lbl.set_max_width_chars(20);

            row_box.append(&icon);
            row_box.append(&name_lbl);
            row_box.append(&path_lbl);
            row.set_child(Some(&row_box));
            
            // Store path in widget name for later retrieval
            row.set_widget_name(&path.to_string_lossy());
            recent_list.append(&row);
        }
    }

    let list_scroll = ScrolledWindow::builder().vexpand(true).build();
    let list_box    = ListBox::new();
    list_box.add_css_class("boxed-list");
    list_box.set_selection_mode(SelectionMode::Multiple);
    list_box.set_activate_on_single_click(false);
    list_scroll.set_child(Some(&list_box));

    let stack = Stack::new();
    stack.add_named(&empty_view,  Some("empty"));
    stack.add_named(&list_scroll, Some("list"));
    stack.set_visible_child_name("empty");

    stack.set_hexpand(true);

    let info_revealer = Revealer::new();
    info_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideLeft);
    let info_sidebar = GBox::new(Orientation::Vertical, 12);
    info_sidebar.set_margin_top(18);
    info_sidebar.set_margin_bottom(18);
    info_sidebar.set_margin_start(18);
    info_sidebar.set_margin_end(18);
    info_sidebar.set_width_request(200);
    info_sidebar.add_css_class("background");
    
    let info_format = Label::builder().halign(gtk4::Align::Start).build();
    let info_files  = Label::builder().halign(gtk4::Align::Start).build();
    let info_usize  = Label::builder().halign(gtk4::Align::Start).build();
    let info_csize  = Label::builder().halign(gtk4::Align::Start).build();
    let info_ratio  = Label::builder().halign(gtk4::Align::Start).build();

    let sidebar_title = Label::builder()
        .label("<b>Properties</b>")
        .use_markup(true)
        .halign(gtk4::Align::Start)
        .build();
    sidebar_title.add_css_class("title-4");

    info_sidebar.append(&sidebar_title);
    info_sidebar.append(&Separator::new(Orientation::Horizontal));
    info_sidebar.append(&info_format);
    info_sidebar.append(&info_files);
    info_sidebar.append(&info_usize);
    info_sidebar.append(&info_csize);
    info_sidebar.append(&info_ratio);

    info_revealer.set_child(Some(&info_sidebar));

    info_btn.connect_toggled(clone!(@strong info_revealer => move |btn| {
        info_revealer.set_reveal_child(btn.is_active());
    }));

    let content_hbox = GBox::new(Orientation::Horizontal, 0);
    content_hbox.append(&stack);
    content_hbox.append(&Separator::new(Orientation::Vertical));
    content_hbox.append(&info_revealer);
    content_hbox.set_vexpand(true);

    let action_bar   = ActionBar::new();
    let info_label   = Label::new(Some("No archive loaded"));
    let extract_btn  = Button::with_label("Extract");
    info_label.add_css_class("dim-label");
    extract_btn.add_css_class("suggested-action");
    action_bar.pack_start(&info_label);
    action_bar.pack_end(&extract_btn);

    root.append(&content_hbox);
    root.append(&action_bar);
    toast_overlay.set_child(Some(&root));
    window.set_child(Some(&toast_overlay));

    let current: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let current_entries: Arc<Mutex<Vec<ArchiveEntry>>> = Arc::new(Mutex::new(Vec::new()));

    open_btn.connect_clicked(clone!(
        @strong window, @strong list_box, @strong stack, @strong back_btn,
        @strong info_label, @strong current, @strong current_entries, @strong toast_overlay, @strong search_entry,
        @strong info_btn, @strong info_format, @strong info_files, @strong info_usize, @strong info_csize, @strong info_ratio
        => move |_| {
            open_dialog(
                &window, &list_box, &stack, &back_btn, &info_label, &current, &current_entries, 
                &toast_overlay, &search_entry, &info_btn, 
                &info_format, &info_files, &info_usize, &info_csize, &info_ratio
            );
        }
    ));

    back_btn.connect_clicked(clone!(
        @strong stack, @strong back_btn, @strong info_label, @strong current, @strong list_box, @strong search_entry, @strong info_btn, @strong info_revealer
        => move |_| {
            stack.set_visible_child_name("empty");
            back_btn.set_visible(false);
            search_entry.set_visible(false);
            search_entry.set_text("");
            info_btn.set_visible(false);
            info_btn.set_active(false);
            info_label.set_text("No archive loaded");
            *current.lock().unwrap() = None;
            while let Some(child) = list_box.first_child() {
                list_box.remove(&child);
            }
        }
    ));

    extract_btn.connect_clicked(clone!(
        @strong window, @strong current, @strong current_entries, @strong list_box, @strong toast_overlay
        => move |_| {
            let path = current.lock().unwrap().clone();
            if let Some(src) = path {
                let selected_rows = list_box.selected_rows();
                let targets = if selected_rows.is_empty() {
                    None
                } else {
                    let entries = current_entries.lock().unwrap();
                    let mut t = Vec::new();
                    for row in selected_rows {
                        let idx: usize = row.widget_name().parse().unwrap_or(0);
                        if let Some(entry) = entries.get(idx) {
                            t.push(entry.name.clone());
                        }
                    }
                    Some(t)
                };
                show_extract_dialog(&window, &src, targets, &toast_overlay);
            }
        }
    ));

    list_box.connect_row_activated(clone!(
        @strong current, @strong current_entries, @strong toast_overlay
        => move |_, row| {
            let path_opt = current.lock().unwrap().clone();
            let entries = current_entries.lock().unwrap().clone();
            
            if let Some(src) = path_opt {
                let index: usize = row.widget_name().parse().unwrap_or(0);
                if let Some(entry) = entries.get(index) {
                    if entry.is_dir { return; }
                    
                    let file_name = entry.name.clone();
                    let overlay = toast_overlay.clone();
                    
                    toast(&overlay, &format!("Opening {}...", file_name));
                    
                    glib::spawn_future_local(async move {
                        let result = gio::spawn_blocking(move || {
                            let temp_dir = std::env::temp_dir().join("arc-cache");
                            let _ = std::fs::create_dir_all(&temp_dir);
                            
                            let fmt = detect_format(&src)?;
                            extract_file(ExtractFileOptions {
                                format: fmt,
                                source: src,
                                dest: temp_dir.clone(),
                                target_file: file_name.clone(),
                                password: None,
                            })?;
                            
                            Ok::<PathBuf, arc_core::ArcError>(temp_dir.join(file_name))
                        }).await;
                        
                        match result {
                            Ok(Ok(p)) => {
                                let file = gio::File::for_path(p);
                                let _ = gio::AppInfo::launch_default_for_uri(&file.uri(), None::<&gio::AppLaunchContext>);
                            }
                            Ok(Err(e)) => toast(&overlay, &format!("Failed to open file: {e}")),
                            Err(e) => toast(&overlay, &format!("Internal error: {:?}", e)),
                        }
                    });
                }
            }
        }
    ));

    new_btn.connect_clicked(clone!(
        @strong window, @strong toast_overlay
        => move |_| {
            show_create_dialog(&window, &toast_overlay);
        }
    ));

    search_entry.connect_search_changed(clone!(@strong list_box => move |entry| {
        let query = entry.text().to_string().to_lowercase();
        let mut child = list_box.first_child();
        while let Some(row_widget) = child {
            if let Some(row) = row_widget.downcast_ref::<ListBoxRow>() {
                if let Some(box_widget) = row.child() {
                    if let Some(row_box) = box_widget.downcast_ref::<GBox>() {
                        // The name label is the second child of the box (icon is first)
                        if let Some(lbl_widget) = row_box.first_child().and_then(|c| c.next_sibling()) {
                            if let Some(lbl) = lbl_widget.downcast_ref::<Label>() {
                                let name = lbl.text().to_lowercase();
                                row.set_visible(query.is_empty() || name.contains(&query));
                            }
                        }
                    }
                }
            }
            child = row_widget.next_sibling();
        }
    }));

    let drop = DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
    drop.connect_drop(clone!(
        @strong list_box, @strong stack, @strong info_label, @strong back_btn,
        @strong current, @strong current_entries, @strong toast_overlay, @strong search_entry,
        @strong info_btn, @strong info_format, @strong info_files, @strong info_usize, @strong info_csize, @strong info_ratio
        => move |_, value, _, _| {
            if let Ok(file) = value.get::<gio::File>() {
                if let Some(path) = file.path() {
                    load(
                        &path, &list_box, &stack, &back_btn, &info_label, &current, &current_entries, 
                        &toast_overlay, &search_entry, &info_btn,
                        &info_format, &info_files, &info_usize, &info_csize, &info_ratio
                    );
                    return true;
                }
            }
            false
        }
    ));
    window.add_controller(drop);

    recent_list.connect_row_activated(clone!(
        @strong list_box, @strong stack, @strong back_btn, @strong info_label, @strong current, 
        @strong current_entries, @strong toast_overlay, @strong search_entry, @strong info_btn,
        @strong info_format, @strong info_files, @strong info_usize, @strong info_csize, @strong info_ratio
        => move |_, row| {
            let path_str = row.widget_name();
            let path = std::path::PathBuf::from(path_str);
            load(
                &path, &list_box, &stack, &back_btn, &info_label, &current, &current_entries, 
                &toast_overlay, &search_entry, &info_btn,
                &info_format, &info_files, &info_usize, &info_csize, &info_ratio
            );
        }
    ));

    window.present();
}

// ─────────────────────────────────────────────────────────────
//  Load an archive into the UI
// ─────────────────────────────────────────────────────────────

fn load(
    path:            &PathBuf,
    list_box:        &ListBox,
    stack:           &Stack,
    back_btn:        &Button,
    info_label:      &Label,
    current:         &Arc<Mutex<Option<PathBuf>>>,
    current_entries: &Arc<Mutex<Vec<ArchiveEntry>>>,
    toast_overlay:   &ToastOverlay,
    search_entry:    &SearchEntry,
    info_btn:        &ToggleButton,
    info_format:     &Label,
    info_files:      &Label,
    info_usize:      &Label,
    info_csize:      &Label,
    info_ratio:      &Label,
) {
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }

    let uri = gio::File::for_path(path).uri();
    gtk4::RecentManager::default().add_item(&uri);

    let format = match detect_format(path) {
        Ok(f) => f,
        Err(e) => {
            toast(toast_overlay, &format!("Unknown format: {e}"));
            return;
        }
    };

    match list_archive(path, &format) {
        Ok(entries) => {
            *current.lock().unwrap() = Some(path.clone());
            *current_entries.lock().unwrap() = entries.clone();

            for (i, entry) in entries.iter().enumerate() {
                let row     = ListBoxRow::new();
                let row_box = GBox::new(Orientation::Horizontal, 12);
                row_box.set_margin_top(8);
                row_box.set_margin_bottom(8);
                row_box.set_margin_start(12);
                row_box.set_margin_end(12);

                let icon = if entry.is_dir {
                    Image::from_icon_name("folder-symbolic")
                } else {
                    let (content_type, _) = gio::content_type_guess(Some(&entry.name), &[]);
                    let gicon = gio::content_type_get_icon(&content_type);
                    Image::from_gicon(&gicon)
                };

                let name_lbl = Label::new(Some(&entry.name));
                name_lbl.set_xalign(0.0);
                name_lbl.set_hexpand(true);
                name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

                let size_lbl = Label::new(Some(&fmt_size(entry.size)));
                size_lbl.add_css_class("dim-label");
                size_lbl.set_xalign(1.0);

                row_box.append(&icon);
                row_box.append(&name_lbl);
                row_box.append(&size_lbl);
                row.set_child(Some(&row_box));
                
                // Store index in widget name for later retrieval
                row.set_widget_name(&i.to_string());
                
                list_box.append(&row);
            }

            let total: u64 = entries.iter().map(|e| e.size).sum();
            info_label.set_label(&format!(
                "{}  ·  {} entries  ·  {}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                entries.len(),
                fmt_size(total)
            ));
            
            // Populate Sidebar Info
            info_format.set_label(&format!("<b>Format:</b> {}", format));
            info_format.set_use_markup(true);
            info_files.set_label(&format!("<b>Files:</b> {}", entries.len()));
            info_files.set_use_markup(true);
            
            info_usize.set_label(&format!("<b>Uncompressed:</b> {}", fmt_size(total)));
            info_usize.set_use_markup(true);
            
            if let Ok(metadata) = std::fs::metadata(path) {
                let c_size = metadata.len();
                info_csize.set_label(&format!("<b>Size on Disk:</b> {}", fmt_size(c_size)));
                info_csize.set_use_markup(true);
                
                if total > 0 {
                    let ratio = (c_size as f64 / total as f64) * 100.0;
                    info_ratio.set_label(&format!("<b>Ratio:</b> {:.1}%", ratio));
                } else {
                    info_ratio.set_label("<b>Ratio:</b> N/A");
                }
                info_ratio.set_use_markup(true);
            }

            stack.set_visible_child_name("list");
            back_btn.set_visible(true);
            search_entry.set_visible(true);
            search_entry.set_text("");
            info_btn.set_visible(true);
        }
        Err(e) => toast(toast_overlay, &format!("Could not read archive: {e}")),
    }
}


fn open_dialog(
    window:          &ApplicationWindow,
    list_box:        &ListBox,
    stack:           &Stack,
    back_btn:        &Button,
    info_label:      &Label,
    current:         &Arc<Mutex<Option<PathBuf>>>,
    current_entries: &Arc<Mutex<Vec<ArchiveEntry>>>,
    toast_overlay:   &ToastOverlay,
    search_entry:    &SearchEntry,
    info_btn:        &ToggleButton,
    info_format:     &Label,
    info_files:      &Label,
    info_usize:      &Label,
    info_csize:      &Label,
    info_ratio:      &Label,
) {
    let filter = FileFilter::new();
    filter.set_name(Some("Archives"));
    for pat in &[
        "*.tar.gz", "*.tgz", "*.tar.bz2", "*.tbz2",
        "*.tar.xz", "*.txz", "*.tar.zst", "*.tar.lz4",
        "*.tar", "*.zip", "*.7z", "*.rar",
        "*.gz", "*.bz2", "*.xz", "*.zst", "*.lz4",
        "*.r00", "*.part1.rar", "*.z01", "*.001",
    ] {
        filter.add_pattern(pat);
    }
    let filters = gio::ListStore::new::<FileFilter>();
    filters.append(&filter);

    let dlg = FileDialog::builder()
        .title("Open Archive")
        .filters(&filters)
        .modal(true)
        .build();

    let window_clone = window.clone();
    glib::spawn_future_local(clone!(
        @strong list_box, @strong stack, @strong info_label, @strong back_btn,
        @strong current, @strong current_entries, @strong toast_overlay, @strong search_entry,
        @strong info_btn, @strong info_format, @strong info_files, @strong info_usize, @strong info_csize, @strong info_ratio
        => async move {
            if let Ok(file) = dlg.open_future(Some(&window_clone)).await {
                if let Some(path) = file.path() {
                    load(
                        &path, &list_box, &stack, &back_btn, &info_label, &current, &current_entries, 
                        &toast_overlay, &search_entry, &info_btn,
                        &info_format, &info_files, &info_usize, &info_csize, &info_ratio
                    );
                }
            }
        }
    ));
}


// ─────────────────────────────────────────────────────────────
//  Extract Dialog
// ─────────────────────────────────────────────────────────────

fn show_extract_dialog(
    parent:       &ApplicationWindow,
    source:       &PathBuf,
    targets:      Option<Vec<String>>,
    toast_overlay: &ToastOverlay,
) {
    let title = if targets.is_none() { "Extract Archive" } else { "Extract Selected Files" };
    let dialog = Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(450)
        .destroy_with_parent(true)
        .build();

    let vbox = GBox::new(Orientation::Vertical, 12);
    vbox.set_margin_top(12);
    vbox.set_margin_bottom(12);
    vbox.set_margin_start(12);
    vbox.set_margin_end(12);

    // Destination
    let dest_box = GBox::new(Orientation::Horizontal, 6);
    let dest_label = Label::new(Some("Extract to:"));
    let dest_entry = Entry::new();
    let default_dest = source.parent().unwrap_or_else(|| std::path::Path::new("")).to_string_lossy().to_string();
    dest_entry.set_text(&default_dest);
    dest_entry.set_hexpand(true);
    let browse_btn = Button::with_label("Browse");
    dest_box.append(&dest_label);
    dest_box.append(&dest_entry);
    dest_box.append(&browse_btn);

    // Password
    let pwd_box = GBox::new(Orientation::Horizontal, 6);
    let pwd_label = Label::new(Some("Password:"));
    let pwd_entry = PasswordEntry::new();
    pwd_entry.set_placeholder_text(Some("Optional"));
    pwd_entry.set_hexpand(true);
    pwd_box.append(&pwd_label);
    pwd_box.append(&pwd_entry);

    // Buttons
    let btn_box = GBox::new(Orientation::Horizontal, 6);
    let cancel_btn = Button::with_label("Cancel");
    let extract_btn = Button::with_label("Extract");
    extract_btn.add_css_class("suggested-action");
    btn_box.append(&cancel_btn);
    btn_box.append(&extract_btn);
    btn_box.set_halign(gtk4::Align::End);

    vbox.append(&dest_box);
    vbox.append(&pwd_box);
    vbox.append(&btn_box);

    dialog.set_child(Some(&vbox));

    browse_btn.connect_clicked(clone!(@strong dialog, @strong dest_entry => move |_| {
        let chooser = FileDialog::builder()
            .title("Select Folder")
            .modal(true)
            .build();
        let dialog_clone = dialog.clone();
        glib::spawn_future_local(clone!(@strong dest_entry => async move {
            if let Ok(file) = chooser.select_folder_future(Some(&dialog_clone)).await {
                if let Some(path) = file.path() {
                    dest_entry.set_text(&path.to_string_lossy());
                }
            }
        }));
    }));

    cancel_btn.connect_clicked(clone!(@strong dialog => move |_| {
        dialog.destroy();
    }));

    let source_clone = source.clone();
    let targets_clone = targets.clone();
    let toast_overlay_clone = toast_overlay.clone();
    
    extract_btn.connect_clicked(clone!(@strong parent, @strong dialog, @strong dest_entry, @strong pwd_entry => move |_| {
        let dest_str = dest_entry.text().to_string();
        let pwd_str = pwd_entry.text().to_string();
        let pwd = if pwd_str.is_empty() { None } else { Some(pwd_str) };
        let dest = PathBuf::from(dest_str);
        let src = source_clone.clone();
        let targets = targets_clone.clone();
        let overlay = toast_overlay_clone.clone();

        dialog.destroy();

        use std::sync::{Arc, Mutex};
        use arc_core::{ConflictAction, ConflictCallback};

        // Channel to send conflict requests from background thread to main thread
        let (conflict_tx, conflict_rx) = async_channel::unbounded::<(String, std::sync::mpsc::SyncSender<(ConflictAction, bool)>)>();
        
        let apply_to_all_state: Arc<Mutex<Option<ConflictAction>>> = Arc::new(Mutex::new(None));
        let state_clone = apply_to_all_state.clone();

        // Main thread receiver: show dialog
        glib::spawn_future_local(clone!(@strong parent => async move {
            while let Ok((filename, reply_tx)) = conflict_rx.recv().await {
                let msg = format!("The file '{}' already exists in the destination folder.", filename);
                let d = adw::MessageDialog::builder()
                    .heading("File Conflict")
                    .body(&msg)
                    .transient_for(&parent)
                    .modal(true)
                    .build();
                
                d.add_response("skip", "Skip");
                d.add_response("keep_both", "Keep Both");
                d.add_response("replace", "Replace");
                d.set_response_appearance("replace", adw::ResponseAppearance::Destructive);

                // Add Apply to all checkbox using the `extra_child` property
                let apply_all_check = CheckButton::with_label("Do this for all conflicts");
                apply_all_check.set_margin_top(12);
                apply_all_check.set_margin_bottom(12);
                apply_all_check.set_halign(gtk4::Align::Center);
                d.set_extra_child(Some(&apply_all_check));

                let (res_tx, res_rx) = async_channel::bounded(1);
                let apply_all_check_clone = apply_all_check.clone();
                d.connect_response(None, move |dlg, response| {
                    let _ = res_tx.send_blocking((response.to_string(), apply_all_check_clone.is_active()));
                    dlg.destroy();
                });

                d.present();
                
                if let Ok((response, apply_all)) = res_rx.recv().await {
                    let action = match response.as_str() {
                        "replace" => ConflictAction::Replace,
                        "keep_both" => ConflictAction::KeepBoth,
                        _ => ConflictAction::Skip,
                    };
                    let _ = reply_tx.send((action, apply_all));
                }
            }
        }));

        let on_conflict: ConflictCallback = Box::new(move |filename| {
            // Check if we already have a saved decision
            if let Ok(guard) = state_clone.lock() {
                if let Some(action) = *guard {
                    return action;
                }
            }

            let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(0);
            if conflict_tx.send_blocking((filename.to_string(), reply_tx)).is_err() {
                return ConflictAction::Skip;
            }

            // Block extraction thread waiting for user response
            if let Ok((action, apply_all)) = reply_rx.recv() {
                if apply_all {
                    if let Ok(mut guard) = state_clone.lock() {
                        *guard = Some(action);
                    }
                }
                action
            } else {
                ConflictAction::Skip
            }
        });

        spawn_with_progress(&parent, "Extracting Archive", move |sender| {
            let fmt = detect_format(&src)?;
            extract(ExtractOptions {
                format: fmt,
                source: src,
                dest: dest.clone(),
                on_progress: Some(Box::new(move |evt| {
                    if let Ok(s) = sender.lock() {
                        let _ = s.send_blocking(evt);
                    }
                })),
                password: pwd,
                targets: targets,
                on_conflict: Some(on_conflict),
            })
        }, &overlay);
    }));

    dialog.present();
}


// ─────────────────────────────────────────────────────────────
//  Create Dialog
// ─────────────────────────────────────────────────────────────

fn show_create_dialog(parent: &ApplicationWindow, toast_overlay: &ToastOverlay) {
    let dialog = Window::builder()
        .title("Create Archive")
        .transient_for(parent)
        .modal(true)
        .default_width(550)
        .default_height(450)
        .destroy_with_parent(true)
        .build();

    let vbox = GBox::new(Orientation::Vertical, 12);
    vbox.set_margin_top(12);
    vbox.set_margin_bottom(12);
    vbox.set_margin_start(12);
    vbox.set_margin_end(12);

    // File List
    let list_scroll = ScrolledWindow::builder().vexpand(true).build();
    let list_box = ListBox::new();
    list_box.add_css_class("boxed-list");
    list_scroll.set_child(Some(&list_box));
    let sources_state: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));

    // Buttons for adding files
    let add_box = GBox::new(Orientation::Horizontal, 6);
    let add_file_btn = Button::with_label("Add Files");
    let add_dir_btn = Button::with_label("Add Folder");
    add_box.append(&add_file_btn);
    add_box.append(&add_dir_btn);

    let refresh_list = clone!(@strong list_box, @strong sources_state => move || {
        while let Some(child) = list_box.first_child() {
            list_box.remove(&child);
        }
        let sources = sources_state.lock().unwrap();
        for src in sources.iter() {
            let row = ListBoxRow::new();
            let label = Label::new(Some(&src.to_string_lossy()));
            label.set_xalign(0.0);
            label.set_margin_start(6);
            label.set_margin_end(6);
            label.set_margin_top(6);
            label.set_margin_bottom(6);
            row.set_child(Some(&label));
            list_box.append(&row);
        }
    });

    add_file_btn.connect_clicked(clone!(@strong dialog, @strong sources_state, @strong refresh_list => move |_| {
        let chooser = FileDialog::builder()
            .title("Select Files")
            .modal(true)
            .build();
        let dialog_clone = dialog.clone();
        glib::spawn_future_local(clone!(@strong sources_state, @strong refresh_list => async move {
            if let Ok(files) = chooser.open_multiple_future(Some(&dialog_clone)).await {
                let mut new_sources = Vec::new();
                for i in 0..files.n_items() {
                    if let Some(item) = files.item(i) {
                        if let Ok(file) = item.downcast::<gio::File>() {
                            if let Some(path) = file.path() {
                                new_sources.push(path);
                            }
                        }
                    }
                }
                sources_state.lock().unwrap().append(&mut new_sources);
                refresh_list();
            }
        }));
    }));

    add_dir_btn.connect_clicked(clone!(@strong dialog, @strong sources_state, @strong refresh_list => move |_| {
        let chooser = FileDialog::builder()
            .title("Select Folder")
            .modal(true)
            .build();
        let dialog_clone = dialog.clone();
        glib::spawn_future_local(clone!(@strong sources_state, @strong refresh_list => async move {
            if let Ok(file) = chooser.select_folder_future(Some(&dialog_clone)).await {
                if let Some(path) = file.path() {
                    sources_state.lock().unwrap().push(path);
                    refresh_list();
                }
            }
        }));
    }));

    // Output controls
    let out_grid = gtk4::Grid::new();
    out_grid.set_row_spacing(6);
    out_grid.set_column_spacing(6);

    let dest_label = Label::new(Some("Save As:"));
    dest_label.set_xalign(1.0);
    let dest_entry = Entry::new();
    dest_entry.set_hexpand(true);
    dest_entry.set_text("archive.tar.gz");
    let dest_browse = Button::with_label("Browse");
    
    let format_label = Label::new(Some("Format:"));
    format_label.set_xalign(1.0);
    let format_model = StringList::new(&["tar.gz", "zip", "tar.zst", "tar.xz", "tar.bz2", "tar", "7z"]);
    let format_drop = DropDown::new(Some(format_model), None::<gtk4::Expression>);

    let level_label = Label::new(Some("Level:"));
    level_label.set_xalign(1.0);
    let level_model = StringList::new(&["1 (Fastest)", "3", "6 (Normal)", "9 (Maximum)"]);
    let level_drop = DropDown::new(Some(level_model), None::<gtk4::Expression>);
    level_drop.set_selected(2); // Normal
    
    let pwd_label = Label::new(Some("Password:"));
    pwd_label.set_xalign(1.0);
    let pwd_entry = PasswordEntry::new();
    pwd_entry.set_placeholder_text(Some("Optional"));
    
    out_grid.attach(&dest_label, 0, 0, 1, 1);
    out_grid.attach(&dest_entry, 1, 0, 1, 1);
    out_grid.attach(&dest_browse, 2, 0, 1, 1);

    out_grid.attach(&format_label, 0, 1, 1, 1);
    out_grid.attach(&format_drop, 1, 1, 2, 1);

    out_grid.attach(&level_label, 0, 2, 1, 1);
    out_grid.attach(&level_drop, 1, 2, 2, 1);

    out_grid.attach(&pwd_label, 0, 3, 1, 1);
    out_grid.attach(&pwd_entry, 1, 3, 2, 1);

    dest_browse.connect_clicked(clone!(@strong dialog, @strong dest_entry => move |_| {
        let chooser = FileDialog::builder()
            .title("Save Archive")
            .initial_name(dest_entry.text().as_str())
            .modal(true)
            .build();
        let dialog_clone = dialog.clone();
        glib::spawn_future_local(clone!(@strong dest_entry => async move {
            if let Ok(file) = chooser.save_future(Some(&dialog_clone)).await {
                if let Some(path) = file.path() {
                    dest_entry.set_text(&path.to_string_lossy());
                }
            }
        }));
    }));

    // Auto-update extension when format is changed
    format_drop.connect_selected_notify(clone!(@strong dest_entry, @strong format_drop => move |_| {
        if let Some(item) = format_drop.selected_item() {
            if let Some(strobj) = item.downcast_ref::<gtk4::StringObject>() {
                let ext = strobj.string();
                let current = dest_entry.text().to_string();
                
                // Only update if the extension doesn't already match
                if !current.ends_with(ext.as_str()) {
                    let path = PathBuf::from(&current);
                    let mut new_path = path.clone();
                    let name = current.split('/').last().unwrap_or("archive");
                    let base = name.split('.').next().unwrap_or("archive");
                    new_path.set_file_name(format!("{}.{}", base, ext));
                    
                    if dest_entry.text().as_str() != new_path.to_string_lossy() {
                        dest_entry.set_text(&new_path.to_string_lossy());
                    }
                }
            }
        }
    }));

    // Auto-select format dropdown when extension is typed
    dest_entry.connect_changed(clone!(@strong format_drop => move |entry| {
        let text = entry.text().to_string();
        let path = PathBuf::from(&text);
        if let Some(fmt) = arc_core::detect_format(&path).ok().or_else(|| arc_core::detect::by_extension(&path)) {
            let target_str = match fmt {
                Format::TarGz => "tar.gz",
                Format::Zip => "zip",
                Format::TarZst => "tar.zst",
                Format::TarXz => "tar.xz",
                Format::TarBz2 => "tar.bz2",
                Format::Tar => "tar",
                Format::SevenZip => "7z",
                Format::Rar => "rar",
                _ => "",
            };
            
            if !target_str.is_empty() {
                if let Some(model) = format_drop.model() {
                    for i in 0..model.n_items() {
                        if let Some(item) = model.item(i) {
                            if let Some(strobj) = item.downcast_ref::<gtk4::StringObject>() {
                                if strobj.string() == target_str && format_drop.selected() != i {
                                    format_drop.set_selected(i);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }));

    let btn_box = GBox::new(Orientation::Horizontal, 6);
    let cancel_btn = Button::with_label("Cancel");
    let compress_btn = Button::with_label("Compress");
    compress_btn.add_css_class("suggested-action");
    btn_box.append(&cancel_btn);
    btn_box.append(&compress_btn);
    btn_box.set_halign(gtk4::Align::End);

    vbox.append(&add_box);
    vbox.append(&list_scroll);
    vbox.append(&out_grid);
    vbox.append(&btn_box);

    dialog.set_child(Some(&vbox));

    cancel_btn.connect_clicked(clone!(@strong dialog => move |_| {
        dialog.destroy();
    }));

    let toast_overlay_clone = toast_overlay.clone();

    compress_btn.connect_clicked(clone!(@strong parent, @strong dialog, @strong dest_entry, @strong pwd_entry, @strong level_drop, @strong sources_state => move |_| {
        let dest_str = dest_entry.text().to_string();
        let pwd_str = pwd_entry.text().to_string();
        let pwd = if pwd_str.is_empty() { None } else { Some(pwd_str) };
        let output = PathBuf::from(dest_str);
        let sources = sources_state.lock().unwrap().clone();
        
        let level = match level_drop.selected() {
            0 => 1,
            1 => 3,
            2 => 6,
            3 => 9,
            _ => 6,
        };

        if sources.is_empty() {
            toast(&toast_overlay_clone, "No files selected");
            return;
        }

        match arc_core::detect::by_extension(&output) {
            Some(fmt) => {
                let overlay = toast_overlay_clone.clone();
                dialog.destroy();

                spawn_with_progress(&parent, "Creating Archive", move |sender| {
                    compress(CompressOptions {
                        format: fmt,
                        level,
                        output: output.clone(),
                        sources,
                        on_progress: Some(Box::new(move |evt| {
                            if let Ok(s) = sender.lock() {
                                let _ = s.send(evt);
                            }
                        })),
                        password: pwd,
                    })
                }, &overlay);
            }
            None => toast(&toast_overlay_clone, "Unknown format based on extension"),
        }
    }));

    dialog.present();
}

// ─────────────────────────────────────────────────────────────
//  Helpers
// ─────────────────────────────────────────────────────────────

fn toast(overlay: &ToastOverlay, msg: &str) {
    overlay.add_toast(Toast::new(msg));
}

fn fmt_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;
    if bytes >= GB      { format!("{:.2} GB", bytes as f64 / GB as f64) }
    else if bytes >= MB { format!("{:.1} MB", bytes as f64 / MB as f64) }
    else if bytes >= KB { format!("{:.1} KB", bytes as f64 / KB as f64) }
    else                { format!("{bytes} B") }
}

fn spawn_with_progress<F>(
    parent: &impl IsA<gtk4::Window>,
    title: &str,
    task: F,
    toast_overlay: &ToastOverlay,
) where
    F: FnOnce(Arc<Mutex<async_channel::Sender<ProgressEvent>>>) -> Result<(), arc_core::ArcError> + Send + 'static,
{
    let dialog = Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(400)
        .destroy_with_parent(true)
        .build();

    let vbox = GBox::new(Orientation::Vertical, 12);
    vbox.set_margin_top(24);
    vbox.set_margin_bottom(24);
    vbox.set_margin_start(24);
    vbox.set_margin_end(24);

    let info_label = Label::new(Some("Preparing..."));
    info_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    let progress_bar = ProgressBar::new();
    progress_bar.set_show_text(true);

    vbox.append(&info_label);
    vbox.append(&progress_bar);
    dialog.set_child(Some(&vbox));
    dialog.present();

    let (sender, receiver) = async_channel::unbounded();
    let sender = Arc::new(Mutex::new(sender));

    let dialog_clone = dialog.clone();
    let overlay_clone = toast_overlay.clone();
    
    glib::spawn_future_local(clone!(@strong info_label, @strong progress_bar, @strong dialog_clone => async move {
        while let Ok(evt) = receiver.recv().await {
            match evt {
                ProgressEvent::Started { total_files } => {
                    if total_files > 0 {
                        info_label.set_text(&format!("Processing {} files...", total_files));
                    } else {
                        info_label.set_text("Processing...");
                    }
                }
                ProgressEvent::File { name, index, total, .. } => {
                    info_label.set_text(&format!("[{}/{}] {}", index, if total > 0 { total.to_string() } else { "?".to_string() }, name));
                    if total > 0 {
                        progress_bar.set_fraction(index as f64 / total as f64);
                        progress_bar.set_text(Some(&format!("{}/{}", index, total)));
                    } else {
                        progress_bar.pulse();
                        progress_bar.set_text(Some(&format!("{} files", index)));
                    }
                }
                ProgressEvent::Warning(w) => {
                    eprintln!("Warning: {}", w);
                }
                ProgressEvent::Finished { total_bytes, elapsed_secs } => {
                    // Show green completion state
                    progress_bar.set_fraction(1.0);
                    progress_bar.add_css_class("success");
                    let size_str = fmt_size(total_bytes);
                    let time_str = if elapsed_secs > 0.0 {
                        format!(" in {:.1}s", elapsed_secs)
                    } else {
                        String::new()
                    };
                    info_label.set_text(&format!("✓ Completed — {}{}", size_str, time_str));
                    info_label.add_css_class("success");
                    progress_bar.set_text(Some("Done"));

                    // Auto-close after 1.5 seconds
                    let d = dialog_clone.clone();
                    let o = overlay_clone.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
                        d.destroy();
                        toast(&o, "✓ Operation completed successfully");
                    });
                }
            }
        }
    }));

    let sender_clone = sender.clone();
    let overlay_err = toast_overlay.clone();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || {
            task(sender_clone)
        }).await;

        match result {
            Ok(Ok(_)) => {}, // Handled by Finished event above
            Ok(Err(e)) => {
                dialog.destroy();
                toast(&overlay_err, &format!("Error: {}", e));
            }
            Err(e) => {
                dialog.destroy();
                toast(&overlay_err, &format!("Internal error: {:?}", e));
            }
        }
    });
}
