import re

with open('src/window.rs', 'r') as f:
    content = f.read()

# 1. Imports
content = content.replace(
    'DropTarget, FileChooserAction, FileChooserDialog, FileFilter,',
    'DropTarget, FileDialog, FileFilter,'
)

# 2. open_dialog
open_dialog_old = """fn open_dialog(
    window:          &ApplicationWindow,
    list_box:        &ListBox,
    stack:           &Stack,
    back_btn:        &Button,
    info_label:      &Label,
    current:         &Arc<Mutex<Option<PathBuf>>>,
    current_entries: &Arc<Mutex<Vec<ArchiveEntry>>>,
    toast_overlay:   &ToastOverlay,
) {
    let dlg = file_chooser(window, "Open Archive", FileChooserAction::Open, "Open");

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
    dlg.add_filter(&filter);

    dlg.connect_response(clone!(
        @strong list_box, @strong stack, @strong info_label, @strong back_btn,
        @strong current, @strong current_entries, @strong toast_overlay
        => move |d, resp| {
            if resp == ResponseType::Accept {
                if let Some(path) = d.file().and_then(|f| f.path()) {
                    load(&path, &list_box, &stack, &back_btn, &info_label, &current, &current_entries, &toast_overlay);
                }
            }
            d.destroy();
        }
    ));

    dlg.show();
}"""

open_dialog_new = """fn open_dialog(
    window:          &ApplicationWindow,
    list_box:        &ListBox,
    stack:           &Stack,
    back_btn:        &Button,
    info_label:      &Label,
    current:         &Arc<Mutex<Option<PathBuf>>>,
    current_entries: &Arc<Mutex<Vec<ArchiveEntry>>>,
    toast_overlay:   &ToastOverlay,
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
        @strong current, @strong current_entries, @strong toast_overlay
        => async move {
            if let Ok(file) = dlg.open_future(Some(&window_clone)).await {
                if let Some(path) = file.path() {
                    load(&path, &list_box, &stack, &back_btn, &info_label, &current, &current_entries, &toast_overlay);
                }
            }
        }
    ));
}"""
content = content.replace(open_dialog_old, open_dialog_new)

# 3. browse_btn in show_extract_dialog
browse_btn_old = """    browse_btn.connect_clicked(clone!(@strong dialog, @strong dest_entry => move |_| {
        let chooser = file_chooser(&dialog, "Select Folder", FileChooserAction::SelectFolder, "Select");
        chooser.connect_response(clone!(@strong dest_entry => move |d, resp| {
            if resp == ResponseType::Accept {
                if let Some(path) = d.file().and_then(|f| f.path()) {
                    dest_entry.set_text(&path.to_string_lossy());
                }
            }
            d.destroy();
        }));
        chooser.show();
    }));"""

browse_btn_new = """    browse_btn.connect_clicked(clone!(@strong dialog, @strong dest_entry => move |_| {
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
    }));"""
content = content.replace(browse_btn_old, browse_btn_new)

# 4. send in show_extract_dialog
send_old1 = """                on_progress: Some(Box::new(move |evt| {
                    if let Ok(s) = sender.lock() {
                        let _ = s.send(evt);
                    }
                })),"""
send_new1 = """                on_progress: Some(Box::new(move |evt| {
                    if let Ok(s) = sender.lock() {
                        let _ = s.send_blocking(evt);
                    }
                })),"""
content = content.replace(send_old1, send_new1)

# 5. add_file_btn in show_create_dialog
add_file_old = """    add_file_btn.connect_clicked(clone!(@strong dialog, @strong sources_state, @strong refresh_list => move |_| {
        let chooser = file_chooser(&dialog, "Select Files", FileChooserAction::Open, "Add");
        chooser.set_select_multiple(true);
        chooser.connect_response(clone!(@strong sources_state, @strong refresh_list => move |d, resp| {
            if resp == ResponseType::Accept {
                let mut new_sources: Vec<PathBuf> = d.files().iter::<gio::File>().filter_map(|r| r.ok()?.path()).collect();
                sources_state.lock().unwrap().append(&mut new_sources);
                refresh_list();
            }
            d.destroy();
        }));
        chooser.show();
    }));"""

add_file_new = """    add_file_btn.connect_clicked(clone!(@strong dialog, @strong sources_state, @strong refresh_list => move |_| {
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
    }));"""
content = content.replace(add_file_old, add_file_new)

# 6. add_dir_btn in show_create_dialog
add_dir_old = """    add_dir_btn.connect_clicked(clone!(@strong dialog, @strong sources_state, @strong refresh_list => move |_| {
        let chooser = file_chooser(&dialog, "Select Folder", FileChooserAction::SelectFolder, "Add");
        chooser.connect_response(clone!(@strong sources_state, @strong refresh_list => move |d, resp| {
            if resp == ResponseType::Accept {
                if let Some(path) = d.file().and_then(|f| f.path()) {
                    sources_state.lock().unwrap().push(path);
                    refresh_list();
                }
            }
            d.destroy();
        }));
        chooser.show();
    }));"""

add_dir_new = """    add_dir_btn.connect_clicked(clone!(@strong dialog, @strong sources_state, @strong refresh_list => move |_| {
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
    }));"""
content = content.replace(add_dir_old, add_dir_new)

# 7. dest_browse in show_create_dialog
dest_browse_old = """    dest_browse.connect_clicked(clone!(@strong dialog, @strong dest_entry => move |_| {
        let chooser = file_chooser(&dialog, "Save Archive", FileChooserAction::Save, "Select");
        chooser.set_current_name(&dest_entry.text());
        chooser.connect_response(clone!(@strong dest_entry => move |d, resp| {
            if resp == ResponseType::Accept {
                if let Some(path) = d.file().and_then(|f| f.path()) {
                    dest_entry.set_text(&path.to_string_lossy());
                }
            }
            d.destroy();
        }));
        chooser.show();
    }));"""

dest_browse_new = """    dest_browse.connect_clicked(clone!(@strong dialog, @strong dest_entry => move |_| {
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
    }));"""
content = content.replace(dest_browse_old, dest_browse_new)

# 8. file_chooser func
file_chooser_old = """fn file_chooser(
    parent: &impl IsA<gtk4::Window>,
    title:  &str,
    action: FileChooserAction,
    accept: &str,
) -> FileChooserDialog {
    let dlg = FileChooserDialog::builder()
        .title(title)
        .transient_for(parent)
        .action(action)
        .modal(true)
        .build();
    dlg.add_button("Cancel", ResponseType::Cancel);
    dlg.add_button(accept, ResponseType::Accept);
    dlg
}

"""
content = content.replace(file_chooser_old, "")

# 9. spawn_with_progress
spawn_with_progress_old = """fn spawn_with_progress<F>(
    parent: &impl IsA<gtk4::Window>,
    title: &str,
    task: F,
) where
    F: FnOnce(Arc<Mutex<glib::Sender<ProgressEvent>>>) -> Result<(), arc_core::ArcError> + Send + 'static,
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

    let (sender, receiver) = glib::MainContext::channel(glib::Priority::DEFAULT);
    let sender = Arc::new(Mutex::new(sender));

    let dialog_clone = dialog.clone();
    
    receiver.attach(None, move |evt| {
        match evt {
            ProgressEvent::Started { total_files } => {
                info_label.set_text(&format!("Processing {} files...", total_files));
            }
            ProgressEvent::File { name, index, total, .. } => {
                info_label.set_text(&format!("Processing: {}", name));
                if total > 0 {
                    progress_bar.set_fraction(index as f64 / total as f64);
                    progress_bar.set_text(Some(&format!("{}/{}", index, total)));
                } else {
                    progress_bar.pulse();
                    progress_bar.set_text(Some(&format!("{}", index)));
                }
            }
            ProgressEvent::Warning(w) => {
                eprintln!("Warning: {}", w);
            }
            ProgressEvent::Finished { .. } => {
                dialog_clone.destroy();
            }
        }
        glib::ControlFlow::Continue
    });"""

spawn_with_progress_new = """fn spawn_with_progress<F>(
    parent: &impl IsA<gtk4::Window>,
    title: &str,
    task: F,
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
    
    glib::spawn_future_local(clone!(@strong info_label, @strong progress_bar, @strong dialog_clone => async move {
        while let Ok(evt) = receiver.recv().await {
            match evt {
                ProgressEvent::Started { total_files } => {
                    info_label.set_text(&format!("Processing {} files...", total_files));
                }
                ProgressEvent::File { name, index, total, .. } => {
                    info_label.set_text(&format!("Processing: {}", name));
                    if total > 0 {
                        progress_bar.set_fraction(index as f64 / total as f64);
                        progress_bar.set_text(Some(&format!("{}/{}", index, total)));
                    } else {
                        progress_bar.pulse();
                        progress_bar.set_text(Some(&format!("{}", index)));
                    }
                }
                ProgressEvent::Warning(w) => {
                    eprintln!("Warning: {}", w);
                }
                ProgressEvent::Finished { .. } => {
                    dialog_clone.destroy();
                }
            }
        }
    }));"""
content = content.replace(spawn_with_progress_old, spawn_with_progress_new)

with open('src/window.rs', 'w') as f:
    f.write(content)

