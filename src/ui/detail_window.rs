use super::*;

impl crate::details_view::State {
    pub(super) fn restore_bar(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut selected = None;
        egui::Area::new("minimized_details".into())
            .anchor(egui::Align2::RIGHT_BOTTOM, [-12., -12.])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                surface(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .button(format!("▣  {}", crate::i18n::text("Gefechtsdetails")))
                            .clicked()
                        {
                            self.minimized = false;
                            selected = Some(self.key.clone());
                        }
                        if ui
                            .button("×")
                            .on_hover_text(crate::i18n::text("Schließen"))
                            .clicked()
                        {
                            self.minimized = false;
                            self.maximized = false;
                        }
                    });
                });
            });
        selected
    }

    pub(crate) fn window(
        &mut self,
        ctx: &egui::Context,
        battle: &Battle,
        profiles: &crate::player_search::Search,
    ) -> bool {
        let mut open = true;
        let bounds = ctx.content_rect();
        let frame = egui::Frame::window(&ctx.style())
            .fill(CANVAS)
            .inner_margin(10);
        let size = bounds.size() - frame.total_margin().sum();
        let window = egui::Window::new("battle_details")
            .id(egui::Id::new(("battle_details", self.maximized)))
            .frame(frame)
            .title_bar(false)
            .collapsible(false)
            .constrain_to(bounds)
            .max_size(size);
        let window = if self.maximized {
            window.fixed_pos(bounds.min).fixed_size(size).movable(false)
        } else {
            window
                .default_size(Vec2::new(1050., 650.).min(size))
                .min_size([420., 240.])
                .resizable(true)
        };
        window.show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(crate::i18n::rich("Gefechtsdetails"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut button = |icon, label| {
                        ui.add_sized([36., 30.], egui::Button::new(RichText::new(icon).size(20.)))
                            .on_hover_text(crate::i18n::text(label))
                            .clicked()
                    };
                    if button("×", "Schließen") {
                        open = false;
                        self.maximized = false;
                    }
                    let (icon, label) = if self.maximized {
                        ("❐", "Wiederherstellen")
                    } else {
                        ("□", "Maximieren")
                    };
                    if button(icon, label) {
                        self.maximized = !self.maximized;
                    }
                    if button("−", "Minimieren") {
                        self.minimized = true;
                        open = false;
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.show(ui, battle, profiles);
                    ui.add_space(12.);
                    egui::CollapsingHeader::new(crate::i18n::widget(
                        "Zusammenfassung & Credits-Abrechnung",
                    ))
                    .default_open(false)
                    .show(ui, |ui| battle_details(ui, battle, self.total_xp()));
                });
        });
        open
    }
}
