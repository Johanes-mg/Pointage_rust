use crate::database::Database;
use crate::models::Utilisateur;
use crate::theme;
use crate::ui::{accueil, bilan, compte, infos, personnel, pointage, Page};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct MainWindowState {
    pub page: Page,
    pub page_precedente: Option<Page>,
    pub accueil: accueil::AccueilState,
    pub personnel: personnel::PersonnelState,
    pub pointage: pointage::PointageState,
    pub bilan: bilan::BilanState,
    pub compte: compte::CompteState,
    pub infos: infos::InfosState,
    pub notification: String,
    pub notification_ok: bool,
    pub notification_expire: Option<Instant>,
    messages_precedents: HashMap<&'static str, (String, bool)>,
    dernier_profil_notif_id: u64,
    dernier_mdp_notif_id: u64,
    dernier_horaires_notif_id: u64,
    dernier_whatsapp_notif_id: u64,
    dernier_bdd_notif_id: u64,
}

impl MainWindowState {
    pub fn new(db: &Database, utilisateur: &Utilisateur) -> Self {
        let mut infos_state = infos::InfosState::new();
        infos_state.horaires = db.get_horaires_reference();
        Self {
            page: Page::Accueil,
            page_precedente: None,
            accueil: accueil::AccueilState::new(),
            personnel: personnel::PersonnelState::new(),
            pointage: pointage::PointageState::new(),
            bilan: bilan::BilanState::new(),
            compte: compte::CompteState::new(db, utilisateur),
            infos: infos_state,
            notification: String::new(),
            notification_ok: true,
            notification_expire: None,
            messages_precedents: HashMap::new(),
            dernier_profil_notif_id: 0,
            dernier_mdp_notif_id: 0,
            dernier_horaires_notif_id: 0,
            dernier_whatsapp_notif_id: 0,
            dernier_bdd_notif_id: 0,
        }
    }

    fn synchroniser_notifications(&mut self) -> bool {
        let mut notification_modifiee = false;

        if self.compte.whatsapp_notif_id != self.dernier_whatsapp_notif_id {
            self.dernier_whatsapp_notif_id = self.compte.whatsapp_notif_id;
            if !self.compte.message_whatsapp.is_empty() {
                self.notification = self.compte.message_whatsapp.clone();
                self.notification_ok = self.compte.message_whatsapp_ok;
                if self.compte.message_whatsapp_ok {
                    self.notification_expire = Some(Instant::now() + Duration::from_secs(1));
                } else {
                    self.notification_expire = None;
                }
                notification_modifiee = true;
            }
        }

        if self.compte.profil_notif_id != self.dernier_profil_notif_id {
            self.dernier_profil_notif_id = self.compte.profil_notif_id;
            if !self.compte.message_profil.is_empty() && !notification_modifiee {
                self.notification = self.compte.message_profil.clone();
                self.notification_ok = self.compte.message_profil_ok;
                self.notification_expire = None;
                notification_modifiee = true;
            }
        }

        if self.compte.mdp_notif_id != self.dernier_mdp_notif_id {
            self.dernier_mdp_notif_id = self.compte.mdp_notif_id;
            if !self.compte.message_mdp.is_empty() && !notification_modifiee {
                self.notification = self.compte.message_mdp.clone();
                self.notification_ok = self.compte.message_mdp_ok;
                self.notification_expire = None;
                notification_modifiee = true;
            }
        }

        if self.compte.horaires_notif_id != self.dernier_horaires_notif_id {
            self.dernier_horaires_notif_id = self.compte.horaires_notif_id;
            if !self.compte.message_horaires.is_empty() && !notification_modifiee {
                self.notification = self.compte.message_horaires.clone();
                self.notification_ok = self.compte.message_horaires_ok;
                self.notification_expire = None;
                notification_modifiee = true;
            }
        }

        if self.compte.bdd_notif_id != self.dernier_bdd_notif_id {
            self.dernier_bdd_notif_id = self.compte.bdd_notif_id;
            if !self.compte.message_bdd.is_empty() && !notification_modifiee {
                self.notification = self.compte.message_bdd.clone();
                self.notification_ok = self.compte.message_bdd_ok;
                self.notification_expire = None;
                notification_modifiee = true;
            }
        }

        let messages = [
            ("accueil", self.accueil.message.clone(), self.accueil.message_ok),
            ("personnel", self.personnel.message.clone(), self.personnel.message_ok),
            (
                "pointage",
                self.pointage.message_action.clone(),
                self.pointage.message_action_ok,
            ),
        ];

        for (cle, texte, ok) in messages {
            let nouvelle_valeur = (texte.clone(), ok);
            let precedente = self.messages_precedents.get(cle);
            if precedente != Some(&nouvelle_valeur) {
                self.messages_precedents.insert(cle, nouvelle_valeur);
                if !texte.is_empty() && !notification_modifiee {
                    self.notification = texte;
                    self.notification_ok = ok;
                    self.notification_expire = None;
                    notification_modifiee = true;
                }
            }
        }
        notification_modifiee
    }

    fn rafraichir_caches(&mut self, db: &Database) {
        if self.compte.import_effectue {
            self.personnel.invalider_cache();
            self.pointage.invalider_cache();
            self.bilan.invalider_cache();
            self.infos.horaires = db.get_horaires_reference();
            self.accueil.message.clear();
            self.compte.import_effectue = false;
        }

        if self.compte.horaires_modifies {
            self.pointage.invalider_cache();
            self.bilan.invalider_cache();
            self.infos.horaires = db.get_horaires_reference();
            self.compte.horaires_modifies = false;
        }

        let ancienne = self.page_precedente;
        let actuelle = self.page;

        if self.personnel.mutation_effectuee {
            self.pointage.invalider_cache();
            self.bilan.invalider_cache();
            self.personnel.mutation_effectuee = false;
        }

        if self.pointage.mutation_effectuee {
            self.bilan.invalider_cache();
            self.pointage.mutation_effectuee = false;
        }

        if actuelle == Page::Bilan && ancienne != Some(Page::Bilan) {
            self.bilan.invalider_cache();
        }

        if actuelle == Page::Infos && ancienne != Some(Page::Infos) {
            self.infos.horaires = db.get_horaires_reference();
        }

        if ancienne == Some(Page::Pointage) && actuelle != Page::Pointage {
            self.bilan.invalider_cache();
        }

        self.page_precedente = Some(actuelle);
    }
}

pub enum MainAction {
    Aucune,
    Deconnexion,
}

pub fn afficher(
    ctx: &egui::Context,
    db: &Database,
    utilisateur: &mut Utilisateur,
    state: &mut MainWindowState,
) -> MainAction {
    if let Some(expire) = state.notification_expire {
        if Instant::now() >= expire {
            state.notification.clear();
            state.notification_expire = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    let mut action = MainAction::Aucune;
    let largeur = ctx.available_rect().width();
    let compact = largeur < 860.0;

    egui::TopBottomPanel::top("topbar")
        .exact_height(68.0)
        .frame(egui::Frame::none().fill(theme::PRIMAIRE))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(16.0);
                theme::image_ui(ui, "logo.png", 40.0, 40.0);
                ui.add_space(12.0);

                if !compact {
                    ui.vertical(|ui| {
                        ui.add_space(16.0);
                        ui.label(
                            egui::RichText::new(&utilisateur.nom_complet)
                                .size(12.0)
                                .color(egui::Color32::from_rgb(200, 215, 235)),
                        );
                    });
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);

                    if theme::bouton_image_seule(ui, "deconnecter.png", 40.0, 22.0) {
                        action = MainAction::Deconnexion;
                    }

                    ui.add_space(16.0);

                    egui::ScrollArea::horizontal()
                        .id_source("nav_scroll")
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let pages = [
                                    (Page::Infos, "infos.png", "Infos"),
                                    (Page::Compte, "compte.png", "Compte"),
                                    (Page::Bilan, "bilan.png", "Bilan"),
                                    (Page::Pointage, "pointage.png", "Pointage"),
                                    (Page::Personnel, "personnel.png", "Personnel"),
                                    (Page::Accueil, "accueil.png", "Accueil"),
                                ];

                                for (page, img, label) in pages {
                                    let actif = state.page == page;
                                    let fond = if actif { theme::ACCENT } else { theme::PRIMAIRE };
                                    let hover_fond = if actif {
                                        theme::ACCENT
                                    } else {
                                        theme::PRIMAIRE_CLAIR
                                    };

                                    if bouton_nav_image(ui, img, label, fond, hover_fond) {
                                        if state.page != page {
                                            state.page = page;
                                        }
                                    }
                                }
                            });
                        });
                });
            });
        });

    state.rafraichir_caches(db);

    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(theme::FOND))
        .show(ctx, |ui| {
            let page = state.page;
            let marge = egui::Margin::symmetric(30.0, 20.0);

            egui::Frame::none().inner_margin(marge).show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.set_width(ui.available_width());

                if !state.notification.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        theme::message_inline(ui, &state.notification, state.notification_ok);
                        if ui.small_button("×").on_hover_text("Fermer le message").clicked() {
                            state.notification.clear();
                            state.notification_expire = None;
                        }
                    });
                    ui.add_space(10.0);
                }

                if page == Page::Bilan {
                    bilan::afficher(ui, db, &mut state.bilan);
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match page {
                            Page::Accueil => accueil::afficher(ui, db, &mut state.accueil),
                            Page::Personnel => personnel::afficher(ui, db, &mut state.personnel),
                            Page::Pointage => pointage::afficher(ui, db, &mut state.pointage),
                            Page::Bilan => {}
                            Page::Compte => {
                                compte::afficher(ui, db, utilisateur, &mut state.compte);
                                if let Some(nouveau_nom) = state.compte.nom_complet_mis_a_jour.take()
                                {
                                    utilisateur.nom_complet = nouveau_nom;
                                }
                                if let Some(nouveau_user) =
                                    state.compte.nom_utilisateur_mis_a_jour.take()
                                {
                                    utilisateur.nom_utilisateur = nouveau_user;
                                }
                            }
                            Page::Infos => infos::afficher(ui, &mut state.infos),
                        });
                }
            });
        });

    if state.synchroniser_notifications() {
        ctx.request_repaint();
    }

    action
}

fn bouton_nav_image(
    ui: &mut egui::Ui,
    fichier: &str,
    texte: &str,
    fond: egui::Color32,
    hover_fond: egui::Color32,
) -> bool {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();

    let galerie = ui.fonts(|f| {
        f.layout_no_wrap(
            texte.to_string(),
            egui::FontId::proportional(12.5),
            egui::Color32::WHITE,
        )
    });
    let largeur_texte = galerie.size().x;
    let largeur = 20.0 + 6.0 + largeur_texte + 20.0;

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(largeur, 40.0), egui::Sense::click());

    let bg = if resp.hovered() { hover_fond } else { fond };

    let painter = ui.painter();
    painter.rect_filled(rect, theme::r_md(), bg);

    let mut x = rect.left() + 10.0;
    if let Some(tex) = theme::image_nette(&ctx, fichier, 18.0, 18.0) {
        let zone = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - 9.0),
            egui::vec2(18.0, 18.0),
        );
        let icon_rect = theme::rect_image_adapte(zone, &tex, ppp);
        painter.image(
            tex.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        x += 18.0 + 6.0;
    }

    painter.text(
        egui::pos2(x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        texte,
        egui::FontId::proportional(12.5),
        egui::Color32::WHITE,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}
