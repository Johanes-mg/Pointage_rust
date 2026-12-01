use crate::database::Database;
use crate::excel_export;
use crate::models::{HorairesReference, Utilisateur};
use crate::theme;
use chrono::{Datelike, Local, NaiveTime};
use rfd::FileDialog;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct CompteState {
    pub nom_complet: String,
    pub nom_utilisateur: String,
    pub nouveau_mdp: String,
    pub confirmation: String,
    pub ref_matin_arr_h: String,
    pub ref_matin_arr_m: String,
    pub ref_matin_sort_h: String,
    pub ref_matin_sort_m: String,
    pub ref_aprem_arr_h: String,
    pub ref_aprem_arr_m: String,
    pub ref_aprem_sort_h: String,
    pub ref_aprem_sort_m: String,
    pub whatsapp_numero: String,
    pub mois_bilan: u32,
    pub annee_bilan: i32,
    pub dernier_bilan_excel: Option<String>,
    pub message_profil: String,
    pub message_profil_ok: bool,
    pub profil_notif_id: u64,
    pub message_mdp: String,
    pub message_mdp_ok: bool,
    pub mdp_notif_id: u64,
    pub message_horaires: String,
    pub message_horaires_ok: bool,
    pub horaires_notif_id: u64,
    pub message_whatsapp: String,
    pub message_whatsapp_ok: bool,
    pub whatsapp_notif_id: u64,
    pub message_bdd: String,
    pub message_bdd_ok: bool,
    pub bdd_notif_id: u64,
    pub import_effectue: bool,
    pub horaires_modifies: bool,
    pub nom_complet_mis_a_jour: Option<String>,
    pub nom_utilisateur_mis_a_jour: Option<String>,
}

impl CompteState {
    pub fn new(db: &Database, u: &Utilisateur) -> Self {
        let whatsapp_numero = db
            .get_parametre("WhatsappDestinataire")
            .ok()
            .flatten()
            .unwrap_or_default();
        let h = db.get_horaires_reference();
        let now = Local::now().date_naive();
        Self {
            nom_complet: u.nom_complet.clone(),
            nom_utilisateur: u.nom_utilisateur.clone(),
            nouveau_mdp: String::new(),
            confirmation: String::new(),
            ref_matin_arr_h: h.matin_arrivee.format("%H").to_string(),
            ref_matin_arr_m: h.matin_arrivee.format("%M").to_string(),
            ref_matin_sort_h: h.matin_sortie.format("%H").to_string(),
            ref_matin_sort_m: h.matin_sortie.format("%M").to_string(),
            ref_aprem_arr_h: h.aprem_arrivee.format("%H").to_string(),
            ref_aprem_arr_m: h.aprem_arrivee.format("%M").to_string(),
            ref_aprem_sort_h: h.aprem_sortie.format("%H").to_string(),
            ref_aprem_sort_m: h.aprem_sortie.format("%M").to_string(),
            whatsapp_numero,
            mois_bilan: now.month(),
            annee_bilan: now.year(),
            dernier_bilan_excel: None,
            message_profil: String::new(),
            message_profil_ok: true,
            profil_notif_id: 0,
            message_mdp: String::new(),
            message_mdp_ok: true,
            mdp_notif_id: 0,
            message_horaires: String::new(),
            message_horaires_ok: true,
            horaires_notif_id: 0,
            message_whatsapp: String::new(),
            message_whatsapp_ok: true,
            whatsapp_notif_id: 0,
            message_bdd: String::new(),
            message_bdd_ok: true,
            bdd_notif_id: 0,
            import_effectue: false,
            horaires_modifies: false,
            nom_complet_mis_a_jour: None,
            nom_utilisateur_mis_a_jour: None,
        }
    }

    fn charger_horaires(&mut self, h: &HorairesReference) {
        self.ref_matin_arr_h = h.matin_arrivee.format("%H").to_string();
        self.ref_matin_arr_m = h.matin_arrivee.format("%M").to_string();
        self.ref_matin_sort_h = h.matin_sortie.format("%H").to_string();
        self.ref_matin_sort_m = h.matin_sortie.format("%M").to_string();
        self.ref_aprem_arr_h = h.aprem_arrivee.format("%H").to_string();
        self.ref_aprem_arr_m = h.aprem_arrivee.format("%M").to_string();
        self.ref_aprem_sort_h = h.aprem_sortie.format("%H").to_string();
        self.ref_aprem_sort_m = h.aprem_sortie.format("%M").to_string();
    }
}

pub fn afficher(
    ui: &mut egui::Ui,
    db: &Database,
    utilisateur: &Utilisateur,
    state: &mut CompteState,
) {
    let dispo = ui.available_width();
    let ecart = 16.0_f32;
    let seuil = 900.0_f32;

    if dispo < seuil {
        carte_profil(ui, db, utilisateur, state);
        ui.add_space(ecart);
        carte_mot_de_passe(ui, db, utilisateur, state);
        ui.add_space(ecart);
        carte_horaires(ui, db, state);
        ui.add_space(ecart);
        carte_whatsapp(ui, db, utilisateur, state);
        ui.add_space(ecart);
        carte_base_de_donnees(ui, db, state);
        ui.add_space(ecart);
    } else {
        let largeur_col = ((dispo - ecart) / 2.0).max(400.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            ui.allocate_ui_with_layout(
                egui::vec2(largeur_col, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(largeur_col);
                    ui.set_max_width(largeur_col);

                    carte_profil(ui, db, utilisateur, state);
                    ui.add_space(ecart);
                    carte_mot_de_passe(ui, db, utilisateur, state);
                    ui.add_space(ecart);
                    carte_base_de_donnees(ui, db, state);
                },
            );

            ui.add_space(ecart);

            ui.allocate_ui_with_layout(
                egui::vec2(largeur_col, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(largeur_col);
                    ui.set_max_width(largeur_col);

                    carte_horaires(ui, db, state);
                    ui.add_space(ecart);
                    carte_whatsapp(ui, db, utilisateur, state);
                },
            );
        });
        ui.add_space(ecart);
    }
}

fn entete_carte(ui: &mut egui::Ui, titre: &str, sous_titre: Option<&str>) {
    ui.label(
        egui::RichText::new(titre)
            .size(15.0)
            .color(theme::PRIMAIRE)
            .strong(),
    );
    if let Some(st) = sous_titre {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(st)
                    .size(11.5)
                    .color(theme::TEXTE_SECONDAIRE),
            )
            .wrap(),
        );
    }
    ui.add_space(10.0);
    theme::separateur(ui);
    ui.add_space(12.0);
}

fn carte_profil(
    ui: &mut egui::Ui,
    db: &Database,
    utilisateur: &Utilisateur,
    state: &mut CompteState,
) {
    theme::carte(ui, |ui| {
        let dispo = ui.available_width();
        ui.set_width(dispo);
        ui.set_max_width(dispo);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("Profil du compte")
                    .size(15.0)
                    .color(theme::PRIMAIRE)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::badge(
                    ui,
                    &format!("Identifiant : {}", utilisateur.nom_utilisateur),
                    theme::SELECTION_JOUR,
                    theme::PRIMAIRE,
                );
            });
        });
        ui.add_space(10.0);
        theme::separateur(ui);
        ui.add_space(12.0);

        let mut enter_profil = false;

        if dispo >= 360.0 {
            let ecart_champs = 12.0_f32;
            let largeur_col = ((dispo - ecart_champs) / 2.0).max(120.0);
            let largeur_input = (largeur_col - 22.0).max(80.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                ui.vertical(|ui| {
                    ui.set_width(largeur_col);
                    ui.label(
                        egui::RichText::new("Nom complet")
                            .size(12.0)
                            .color(theme::TEXTE_SECONDAIRE)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    let reponse = ui.add(
                        egui::TextEdit::singleline(&mut state.nom_complet)
                            .id(egui::Id::new("compte_nom_complet"))
                            .desired_width(largeur_input)
                            .margin(egui::vec2(10.0, 9.0)),
                    );
                    if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        ui.memory_mut(|m| m.request_focus(egui::Id::new("compte_nom_utilisateur")));
                    }
                });

                ui.add_space(ecart_champs);

                ui.vertical(|ui| {
                    ui.set_width(largeur_col);
                    ui.label(
                        egui::RichText::new("Nom d'utilisateur")
                            .size(12.0)
                            .color(theme::TEXTE_SECONDAIRE)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    let reponse = ui.add(
                        egui::TextEdit::singleline(&mut state.nom_utilisateur)
                            .id(egui::Id::new("compte_nom_utilisateur"))
                            .desired_width(largeur_input)
                            .margin(egui::vec2(10.0, 9.0)),
                    );
                    if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter_profil = true;
                    }
                });
            });
        } else {
            let largeur_input = (dispo - 22.0).max(80.0);
            ui.label(
                egui::RichText::new("Nom complet")
                    .size(12.0)
                    .color(theme::TEXTE_SECONDAIRE)
                    .strong(),
            );
            ui.add_space(4.0);
            let r1 = ui.add(
                egui::TextEdit::singleline(&mut state.nom_complet)
                    .id(egui::Id::new("compte_nom_complet"))
                    .desired_width(largeur_input)
                    .margin(egui::vec2(10.0, 9.0)),
            );
            if r1.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ui.memory_mut(|m| m.request_focus(egui::Id::new("compte_nom_utilisateur")));
            }
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Nom d'utilisateur")
                    .size(12.0)
                    .color(theme::TEXTE_SECONDAIRE)
                    .strong(),
            );
            ui.add_space(4.0);
            let r2 = ui.add(
                egui::TextEdit::singleline(&mut state.nom_utilisateur)
                    .id(egui::Id::new("compte_nom_utilisateur"))
                    .desired_width(largeur_input)
                    .margin(egui::vec2(10.0, 9.0)),
            );
            if r2.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                enter_profil = true;
            }
        }

        ui.add_space(14.0);

        if theme::bouton_image_texte(
            ui,
            "enregistrer_compte.png",
            "Enregistrer",
            175.0,
            40.0,
        ) {
            enter_profil = true;
        }

        if enter_profil {
            let nom_propre = state.nom_complet.trim().to_string();
            let user_propre = state.nom_utilisateur.trim().to_string();
            if nom_propre.is_empty() {
                state.message_profil = "Le nom complet est obligatoire.".into();
                state.message_profil_ok = false;
                state.profil_notif_id = state.profil_notif_id.wrapping_add(1);
            } else if user_propre.is_empty() {
                state.message_profil = "Le nom d'utilisateur est obligatoire.".into();
                state.message_profil_ok = false;
                state.profil_notif_id = state.profil_notif_id.wrapping_add(1);
            } else {
                match db.mettre_a_jour_profil(
                    utilisateur.id,
                    &utilisateur.nom_utilisateur,
                    &user_propre,
                    &nom_propre,
                ) {
                    Ok(user_enregistre) => {
                        state.nom_complet = nom_propre.clone();
                        state.nom_utilisateur = user_enregistre.clone();
                        state.nom_complet_mis_a_jour = Some(nom_propre);
                        state.nom_utilisateur_mis_a_jour = Some(user_enregistre);
                        state.message_profil = "Profil mis à jour.".into();
                        state.message_profil_ok = true;
                        state.profil_notif_id = state.profil_notif_id.wrapping_add(1);
                    }
                    Err(e) => {
                        state.message_profil = format!("Erreur : {}", e);
                        state.message_profil_ok = false;
                        state.profil_notif_id = state.profil_notif_id.wrapping_add(1);
                    }
                }
            }
        }
    });
}

fn carte_mot_de_passe(
    ui: &mut egui::Ui,
    db: &Database,
    utilisateur: &Utilisateur,
    state: &mut CompteState,
) {
    theme::carte(ui, |ui| {
        let dispo = ui.available_width();
        ui.set_width(dispo);
        ui.set_max_width(dispo);
        entete_carte(ui, "Changer le mot de passe", None);

        let mut valider = false;

        if dispo >= 360.0 {
            let ecart_champs = 12.0_f32;
            let largeur_col = ((dispo - ecart_champs) / 2.0).max(120.0);
            let largeur_input = (largeur_col - 22.0).max(80.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                ui.vertical(|ui| {
                    ui.set_width(largeur_col);
                    ui.label(
                        egui::RichText::new("Nouveau mot de passe")
                            .size(12.0)
                            .color(theme::TEXTE_SECONDAIRE)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    let reponse = ui.add(
                        egui::TextEdit::singleline(&mut state.nouveau_mdp)
                            .id(egui::Id::new("compte_nouveau_mdp"))
                            .hint_text("8 caractères minimum")
                            .password(false)
                            .desired_width(largeur_input)
                            .margin(egui::vec2(10.0, 9.0)),
                    );
                    if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        ui.memory_mut(|m| m.request_focus(egui::Id::new("compte_confirmation")));
                    }
                });

                ui.add_space(ecart_champs);

                ui.vertical(|ui| {
                    ui.set_width(largeur_col);
                    ui.label(
                        egui::RichText::new("Confirmer le mot de passe")
                            .size(12.0)
                            .color(theme::TEXTE_SECONDAIRE)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    let reponse = ui.add(
                        egui::TextEdit::singleline(&mut state.confirmation)
                            .id(egui::Id::new("compte_confirmation"))
                            .hint_text("Répéter le mot de passe")
                            .password(false)
                            .desired_width(largeur_input)
                            .margin(egui::vec2(10.0, 9.0)),
                    );
                    if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        valider = true;
                    }
                });
            });
        } else {
            let largeur_input = (dispo - 22.0).max(80.0);
            ui.label(
                egui::RichText::new("Nouveau mot de passe")
                    .size(12.0)
                    .color(theme::TEXTE_SECONDAIRE)
                    .strong(),
            );
            ui.add_space(4.0);
            let r1 = ui.add(
                egui::TextEdit::singleline(&mut state.nouveau_mdp)
                    .id(egui::Id::new("compte_nouveau_mdp"))
                    .hint_text("8 caractères minimum")
                    .password(false)
                    .desired_width(largeur_input)
                    .margin(egui::vec2(10.0, 9.0)),
            );
            if r1.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ui.memory_mut(|m| m.request_focus(egui::Id::new("compte_confirmation")));
            }
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Confirmer le mot de passe")
                    .size(12.0)
                    .color(theme::TEXTE_SECONDAIRE)
                    .strong(),
            );
            ui.add_space(4.0);
            let r2 = ui.add(
                egui::TextEdit::singleline(&mut state.confirmation)
                    .id(egui::Id::new("compte_confirmation"))
                    .hint_text("Répéter le mot de passe")
                    .password(false)
                    .desired_width(largeur_input)
                    .margin(egui::vec2(10.0, 9.0)),
            );
            if r2.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                valider = true;
            }
        }

        ui.add_space(14.0);

        if theme::bouton_image_texte(ui, "pass.png", "Changer le mot de passe", 240.0, 40.0) {
            valider = true;
        }

        if valider {
            valider_mdp(db, utilisateur, state);
        }
    });
}

fn carte_horaires(ui: &mut egui::Ui, db: &Database, state: &mut CompteState) {
    theme::carte(ui, |ui| {
        let dispo = ui.available_width();
        ui.set_width(dispo);
        ui.set_max_width(dispo);
        entete_carte(
            ui,
            "Horaires de référence",
            Some(
                "Règle des 15 min : tolérance maximale de +15 min à l'arrivée, et départ autorisé au plus tôt 15 min avant la sortie.",
            ),
        );

        if dispo >= 640.0 {
            ui.columns(2, |cols| {
                bloc_horaire_ref(
                    &mut cols[0],
                    "MATIN",
                    egui::Color32::from_rgb(245, 250, 255),
                    "ref_m_arr",
                    &mut state.ref_matin_arr_h,
                    &mut state.ref_matin_arr_m,
                    "08",
                    "00",
                    "ref_m_sort",
                    &mut state.ref_matin_sort_h,
                    &mut state.ref_matin_sort_m,
                    "12",
                    "00",
                );
                bloc_horaire_ref(
                    &mut cols[1],
                    "APRÈS-MIDI",
                    egui::Color32::from_rgb(255, 250, 245),
                    "ref_a_arr",
                    &mut state.ref_aprem_arr_h,
                    &mut state.ref_aprem_arr_m,
                    "14",
                    "00",
                    "ref_a_sort",
                    &mut state.ref_aprem_sort_h,
                    &mut state.ref_aprem_sort_m,
                    "16",
                    "00",
                );
            });
        } else {
            bloc_horaire_ref(
                ui,
                "MATIN",
                egui::Color32::from_rgb(245, 250, 255),
                "ref_m_arr",
                &mut state.ref_matin_arr_h,
                &mut state.ref_matin_arr_m,
                "08",
                "00",
                "ref_m_sort",
                &mut state.ref_matin_sort_h,
                &mut state.ref_matin_sort_m,
                "12",
                "00",
            );
            ui.add_space(10.0);
            bloc_horaire_ref(
                ui,
                "APRÈS-MIDI",
                egui::Color32::from_rgb(255, 250, 245),
                "ref_a_arr",
                &mut state.ref_aprem_arr_h,
                &mut state.ref_aprem_arr_m,
                "14",
                "00",
                "ref_a_sort",
                &mut state.ref_aprem_sort_h,
                &mut state.ref_aprem_sort_m,
                "16",
                "00",
            );
        }

        ui.add_space(14.0);

        if theme::bouton_image_texte(
            ui,
            "enregistrer.png",
            "Enregistrer les horaires",
            230.0,
            40.0,
        ) {
            valider_horaires(db, state);
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn bloc_horaire_ref(
    ui: &mut egui::Ui,
    titre: &str,
    fond: egui::Color32,
    id_arr: &str,
    arr_h: &mut String,
    arr_m: &mut String,
    hint_arr_h: &str,
    hint_arr_m: &str,
    id_sort: &str,
    sort_h: &mut String,
    sort_m: &mut String,
    hint_sort_h: &str,
    hint_sort_m: &str,
) {
    egui::Frame::none()
        .fill(fond)
        .rounding(theme::r_md())
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDURE))
        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(titre)
                    .size(12.0)
                    .color(theme::PRIMAIRE)
                    .strong(),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Arrivée")
                        .size(12.0)
                        .color(theme::TEXTE_SECONDAIRE)
                        .strong(),
                );
                ui.add_space(4.0);
                champ_heure_ref(ui, id_arr, arr_h, arr_m, hint_arr_h, hint_arr_m);
                ui.add_space(18.0);
                ui.label(
                    egui::RichText::new("Sortie")
                        .size(12.0)
                        .color(theme::TEXTE_SECONDAIRE)
                        .strong(),
                );
                ui.add_space(4.0);
                champ_heure_ref(ui, id_sort, sort_h, sort_m, hint_sort_h, hint_sort_m);
            });
        });
}

fn carte_whatsapp(
    ui: &mut egui::Ui,
    db: &Database,
    utilisateur: &Utilisateur,
    state: &mut CompteState,
) {
    theme::carte(ui, |ui| {
        let dispo = ui.available_width();
        ui.set_width(dispo);
        ui.set_max_width(dispo);
        entete_carte(
            ui,
            "Envoi du bilan (WhatsApp)",
            Some("Envoyer le bilan mensuel Excel à un contact WhatsApp."),
        );

        let mut sauvegarder_whatsapp = false;
        let largeur_numero = (dispo - 22.0).max(160.0);

        ui.label(
            egui::RichText::new("Numéro WhatsApp")
                .size(12.0)
                .color(theme::TEXTE_SECONDAIRE)
                .strong(),
        );
        ui.add_space(4.0);
        let reponse = ui.add(
            egui::TextEdit::singleline(&mut state.whatsapp_numero)
                .id(egui::Id::new("compte_whatsapp_numero"))
                .hint_text("+261 34 00 000 00")
                .desired_width(largeur_numero)
                .margin(egui::vec2(10.0, 9.0)),
        );
        if reponse.changed() {
            sauvegarder_whatsapp = true;
        }
        if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            sauvegarder_whatsapp = true;
        }

        if sauvegarder_whatsapp {
            let _ = db.set_parametre("WhatsappDestinataire", state.whatsapp_numero.trim());
        }

        ui.add_space(12.0);

        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Mois du bilan")
                        .size(12.0)
                        .color(theme::TEXTE_SECONDAIRE)
                        .strong(),
                );
                ui.add_space(4.0);
                let mois_fr = [
                    "Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août",
                    "Septembre", "Octobre", "Novembre", "Décembre",
                ];
                let mois_label = mois_fr[(state.mois_bilan.saturating_sub(1) as usize).min(11)];
                ui.allocate_ui_with_layout(
                    egui::vec2(160.0, 34.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        egui::ComboBox::from_id_source("compte_mois_bilan")
                            .selected_text(mois_label)
                            .width(156.0)
                            .show_ui(ui, |ui| {
                                for (idx, nom_m) in mois_fr.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut state.mois_bilan,
                                        (idx + 1) as u32,
                                        *nom_m,
                                    );
                                }
                            });
                    },
                );
            });

            ui.add_space(16.0);

            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Année")
                        .size(12.0)
                        .color(theme::TEXTE_SECONDAIRE)
                        .strong(),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("-").size(14.0).strong())
                                .fill(egui::Color32::WHITE)
                                .stroke(egui::Stroke::new(1.0_f32, theme::BORDURE))
                                .rounding(theme::r_sm())
                                .min_size(egui::vec2(30.0, 34.0)),
                        )
                        .clicked()
                    {
                        state.annee_bilan = (state.annee_bilan - 1).max(2000);
                    }
                    egui::Frame::none()
                        .fill(egui::Color32::WHITE)
                        .rounding(theme::r_sm())
                        .stroke(egui::Stroke::new(1.0_f32, theme::BORDURE))
                        .inner_margin(egui::Margin::symmetric(12.0, 7.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(state.annee_bilan.to_string())
                                    .size(13.5)
                                    .color(theme::TEXTE)
                                    .strong(),
                            );
                        });
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("+").size(14.0).strong())
                                .fill(egui::Color32::WHITE)
                                .stroke(egui::Stroke::new(1.0_f32, theme::BORDURE))
                                .rounding(theme::r_sm())
                                .min_size(egui::vec2(30.0, 34.0)),
                        )
                        .clicked()
                    {
                        state.annee_bilan = (state.annee_bilan + 1).min(2100);
                    }
                });
            });
        });

        ui.add_space(14.0);

        let mut ouvrir_excel_clique: Option<String> = None;

        ui.horizontal_wrapped(|ui| {
            if theme::bouton_image_texte_bleu(ui, "envoyer.png", "Envoyer sur WhatsApp", 220.0, 40.0)
            {
                envoyer_bilan_whatsapp(db, utilisateur, state);
            }

            if let Some(ref chemin) = state.dernier_bilan_excel {
                ui.add_space(10.0);
                if theme::bouton_image_texte(
                    ui,
                    "exporter.png",
                    "Ouvrir le fichier Excel",
                    210.0,
                    40.0,
                ) {
                    ouvrir_excel_clique = Some(chemin.clone());
                }
            }
        });

        if let Some(chemin) = ouvrir_excel_clique {
            if let Err(e) = ouvrir_fichier_excel(&chemin) {
                state.message_whatsapp = format!("Ouverture du fichier Excel impossible : {}", e);
                state.message_whatsapp_ok = false;
                state.whatsapp_notif_id = state.whatsapp_notif_id.wrapping_add(1);
            }
        }
    });
}

fn carte_base_de_donnees(ui: &mut egui::Ui, db: &Database, state: &mut CompteState) {
    theme::carte(ui, |ui| {
        let dispo = ui.available_width();
        ui.set_width(dispo);
        ui.set_max_width(dispo);
        entete_carte(ui, "Base de données", None);

        ui.label(
            egui::RichText::new("Fichier actif :")
                .size(12.0)
                .color(theme::TEXTE_SECONDAIRE)
                .strong(),
        );
        ui.add_space(4.0);

        egui::Frame::none()
            .fill(theme::FOND)
            .rounding(theme::r_sm())
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDURE))
            .inner_margin(egui::Margin::symmetric(10.0, 7.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(db.chemin_base_actuel())
                            .monospace()
                            .size(11.5)
                            .color(theme::TEXTE),
                    )
                    .wrap(),
                );
            });

        ui.add_space(14.0);

        let largeur_btn = if dispo >= 440.0 {
            ((dispo - 10.0) / 2.0).min(240.0)
        } else {
            dispo.min(240.0)
        };

        ui.horizontal_wrapped(|ui| {
            if theme::bouton_image_texte(
                ui,
                "exporter.png",
                "Exporter la base (.db)",
                largeur_btn,
                40.0,
            ) {
                if let Some(chemin) = FileDialog::new()
                    .set_title("Exporter la base de donnees")
                    .add_filter("Base SQLite", &["db"])
                    .set_file_name(format!(
                        "pointage_sauvegarde_{}.db",
                        chrono::Local::now().format("%Y-%m-%d")
                    ))
                    .save_file()
                {
                    match db.exporter_base(&chemin.to_string_lossy()) {
                        Ok(_) => {
                            state.message_bdd = format!("Base exportée : {}", chemin.display());
                            state.message_bdd_ok = true;
                            state.bdd_notif_id = state.bdd_notif_id.wrapping_add(1);
                        }
                        Err(e) => {
                            state.message_bdd = format!("Erreur : {}", e);
                            state.message_bdd_ok = false;
                            state.bdd_notif_id = state.bdd_notif_id.wrapping_add(1);
                        }
                    }
                }
            }
            ui.add_space(10.0);
            if theme::bouton_image_texte(
                ui,
                "ajouter.png",
                "Importer une base (.db)",
                largeur_btn,
                40.0,
            ) {
                if let Some(chemin) = FileDialog::new()
                    .set_title("Selectionner une base a importer")
                    .add_filter("Base SQLite", &["db"])
                    .pick_file()
                {
                    match db.importer_base(&chemin.to_string_lossy()) {
                        Ok(_) => {
                            state.whatsapp_numero = db
                                .get_parametre("WhatsappDestinataire")
                                .ok()
                                .flatten()
                                .unwrap_or_default();
                            let h = db.get_horaires_reference();
                            state.charger_horaires(&h);
                            state.horaires_modifies = true;
                            state.message_bdd =
                                "Données importées avec succès. Votre compte est conservé.".into();
                            state.message_bdd_ok = true;
                            state.bdd_notif_id = state.bdd_notif_id.wrapping_add(1);
                            state.import_effectue = true;
                        }
                        Err(e) => {
                            state.message_bdd = format!("Erreur : {}", e);
                            state.message_bdd_ok = false;
                            state.bdd_notif_id = state.bdd_notif_id.wrapping_add(1);
                        }
                    }
                }
            }
        });

        ui.add_space(12.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "L'import fusionne les données sans remplacer votre base : les employés, pointages, congés, jours fériés et paramètres manquants sont ajoutés sans doublon. Votre compte et vos identifiants restent privés.",
                )
                .size(11.5)
                .color(theme::TEXTE_SECONDAIRE),
            )
            .wrap(),
        );
    });
}

fn nettoyer_deux_chiffres(valeur: &mut String) {
    let propre: String = valeur.chars().filter(|c| c.is_ascii_digit()).take(2).collect();
    if *valeur != propre {
        *valeur = propre;
    }
}

fn parser_heure_obligatoire(h_str: &str, m_str: &str) -> Result<NaiveTime, String> {
    let h_trim = h_str.trim();
    if h_trim.is_empty() {
        return Err("Toutes les heures de référence sont obligatoires.".into());
    }
    let heure = h_trim
        .parse::<u32>()
        .map_err(|_| "Heure invalide (00 à 23).".to_string())?;
    let m_trim = m_str.trim();
    let minute = if m_trim.is_empty() {
        0
    } else {
        m_trim
            .parse::<u32>()
            .map_err(|_| "Minute invalide (00 à 59).".to_string())?
    };
    NaiveTime::from_hms_opt(heure, minute, 0)
        .ok_or_else(|| "Horaire invalide : heures entre 00 et 23, minutes entre 00 et 59.".into())
}

fn champ_heure_ref(
    ui: &mut egui::Ui,
    id_prefix: &str,
    h_str: &mut String,
    m_str: &mut String,
    hint_h: &str,
    hint_m: &str,
) {
    let id_h = egui::Id::new(format!("{}_h", id_prefix));
    let id_m = egui::Id::new(format!("{}_m", id_prefix));

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;

        let r_h = ui.add(
            egui::TextEdit::singleline(h_str)
                .id(id_h)
                .desired_width(30.0)
                .hint_text(hint_h)
                .horizontal_align(egui::Align::Center)
                .margin(egui::vec2(3.0, 5.0)),
        );

        ui.label(
            egui::RichText::new(":")
                .size(13.0)
                .color(theme::TEXTE_SECONDAIRE)
                .strong(),
        );

        let r_m = ui.add(
            egui::TextEdit::singleline(m_str)
                .id(id_m)
                .desired_width(30.0)
                .hint_text(hint_m)
                .horizontal_align(egui::Align::Center)
                .margin(egui::vec2(3.0, 5.0)),
        );

        if r_h.changed() {
            nettoyer_deux_chiffres(h_str);
            if h_str.len() == 2 {
                ui.memory_mut(|m| m.request_focus(id_m));
            }
        }
        if r_m.changed() {
            nettoyer_deux_chiffres(m_str);
        }
        if r_h.lost_focus() || r_m.lost_focus() {
            if let Ok(t) = parser_heure_obligatoire(h_str, m_str) {
                *h_str = t.format("%H").to_string();
                *m_str = t.format("%M").to_string();
            }
        }
    });
}

fn lire_horaires_saisis(state: &CompteState) -> Result<HorairesReference, String> {
    Ok(HorairesReference {
        matin_arrivee: parser_heure_obligatoire(&state.ref_matin_arr_h, &state.ref_matin_arr_m)?,
        matin_sortie: parser_heure_obligatoire(&state.ref_matin_sort_h, &state.ref_matin_sort_m)?,
        aprem_arrivee: parser_heure_obligatoire(&state.ref_aprem_arr_h, &state.ref_aprem_arr_m)?,
        aprem_sortie: parser_heure_obligatoire(&state.ref_aprem_sort_h, &state.ref_aprem_sort_m)?,
    })
}

fn valider_horaires(db: &Database, state: &mut CompteState) {
    state.message_horaires.clear();
    match lire_horaires_saisis(state) {
        Ok(h) => match db.set_horaires_reference(&h) {
            Ok(()) => {
                state.charger_horaires(&h);
                state.horaires_modifies = true;
                state.message_horaires = "Horaires de référence enregistrés.".into();
                state.message_horaires_ok = true;
                state.horaires_notif_id = state.horaires_notif_id.wrapping_add(1);
            }
            Err(e) => {
                state.message_horaires = e;
                state.message_horaires_ok = false;
                state.horaires_notif_id = state.horaires_notif_id.wrapping_add(1);
            }
        },
        Err(e) => {
            state.message_horaires = e;
            state.message_horaires_ok = false;
            state.horaires_notif_id = state.horaires_notif_id.wrapping_add(1);
        }
    }
}

fn valider_mdp(db: &Database, utilisateur: &Utilisateur, state: &mut CompteState) {
    state.message_mdp.clear();
    if state.nouveau_mdp.is_empty() || state.confirmation.is_empty() {
        state.message_mdp = "Tous les champs sont obligatoires.".into();
        state.message_mdp_ok = false;
    } else if state.nouveau_mdp.chars().count() < 8 {
        state.message_mdp = "Le nouveau mot de passe doit contenir au moins 8 caractères.".into();
        state.message_mdp_ok = false;
    } else if state.nouveau_mdp != state.confirmation {
        state.message_mdp = "Les deux mots de passe ne correspondent pas.".into();
        state.message_mdp_ok = false;
    } else {
        match db.changer_mot_de_passe(utilisateur.id, &state.nouveau_mdp) {
            Ok(()) => {
                state.message_mdp = "Mot de passe changé avec succès.".into();
                state.message_mdp_ok = true;
                state.nouveau_mdp.clear();
                state.confirmation.clear();
            }
            Err(e) => {
                state.message_mdp = format!("Erreur : {}", e);
                state.message_mdp_ok = false;
            }
        }
    }
    state.mdp_notif_id = state.mdp_notif_id.wrapping_add(1);
}

fn normaliser_numero_whatsapp(saisie: &str) -> String {
    let mut chiffres = String::new();
    for c in saisie.trim().chars() {
        if c.is_ascii_digit() {
            chiffres.push(c);
        }
    }
    if let Some(reste) = chiffres.strip_prefix("00") {
        reste.to_string()
    } else {
        chiffres
    }
}

fn encodage_url(texte: &str) -> String {
    let mut out = String::with_capacity(texte.len() * 3);
    for b in texte.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            b'\n' => out.push_str("%0A"),
            byte => {
                out.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    out
}

fn envoyer_bilan_whatsapp(db: &Database, utilisateur: &Utilisateur, state: &mut CompteState) {
    state.message_whatsapp.clear();

    let numero_saisi = state.whatsapp_numero.trim().to_string();
    let numero_wa = normaliser_numero_whatsapp(&numero_saisi);
    if numero_wa.len() < 8 {
        state.message_whatsapp =
            "Veuillez saisir un numéro WhatsApp valide (avec indicatif pays, ex. +261340000000)."
                .into();
        state.message_whatsapp_ok = false;
        state.whatsapp_notif_id = state.whatsapp_notif_id.wrapping_add(1);
        return;
    }

    if let Err(e) = db.set_parametre("WhatsappDestinataire", &numero_saisi) {
        state.message_whatsapp = format!("Enregistrement du numéro impossible : {}", e);
        state.message_whatsapp_ok = false;
        state.whatsapp_notif_id = state.whatsapp_notif_id.wrapping_add(1);
        return;
    }

    let nom_actif = if state.nom_complet.trim().is_empty() {
        utilisateur.nom_complet.trim()
    } else {
        state.nom_complet.trim()
    };

    let chemin_excel = match excel_export::exporter_bilan_mensuel(
        db,
        state.annee_bilan,
        state.mois_bilan,
        nom_actif,
    ) {
        Ok(c) => c,
        Err(e) => {
            state.message_whatsapp = format!("Génération du bilan Excel impossible : {}", e);
            state.message_whatsapp_ok = false;
            state.whatsapp_notif_id = state.whatsapp_notif_id.wrapping_add(1);
            return;
        }
    };

    state.dernier_bilan_excel = Some(chemin_excel.clone());

    let mois_fr = [
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
        "septembre", "octobre", "novembre", "décembre",
    ];
    let mois_nom = mois_fr[(state.mois_bilan.saturating_sub(1) as usize).min(11)];
    let message = format!(
        "Bonjour, voici le bilan de ce mois de {} du {}",
        mois_nom, nom_actif
    );

    ouvrir_dossier_exports(&chemin_excel);

    match ouvrir_whatsapp_message(&numero_wa, &message) {
        Ok(()) => {
            state.message_whatsapp = "Fichier envoyé".into();
            state.message_whatsapp_ok = true;
            state.whatsapp_notif_id = state.whatsapp_notif_id.wrapping_add(1);
        }
        Err(e) => {
            state.message_whatsapp = format!("Ouverture de WhatsApp impossible : {}", e);
            state.message_whatsapp_ok = false;
            state.whatsapp_notif_id = state.whatsapp_notif_id.wrapping_add(1);
        }
    }
}

fn ouvrir_whatsapp_message(numero_wa: &str, message: &str) -> Result<(), String> {
    let texte_encode = encodage_url(message);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let uri_app = format!("whatsapp://send?phone={}&text={}", numero_wa, texte_encode);
        let url_web = format!("https://wa.me/{}?text={}", numero_wa, texte_encode);
        let script = format!(
            "$hasApp = (Test-Path 'Registry::HKEY_CLASSES_ROOT\\whatsapp') -or (Test-Path 'HKCU:\\Software\\Classes\\whatsapp')\n\
             if ($hasApp) {{ Start-Process '{}' }} else {{ Start-Process '{}' }}",
            uri_app, url_web
        );
        let statut = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        if statut.success() {
            return Ok(());
        }
        return Err("Impossible de lancer WhatsApp.".into());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let url = format!("https://wa.me/{}?text={}", numero_wa, texte_encode);
        Command::new("xdg-open")
            .arg(&url)
            .status()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn ouvrir_dossier_exports(chemin_fichier: &str) {
    let dossier = Path::new(chemin_fichier)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(chemin_fichier));
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer.exe").arg(&dossier).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("xdg-open").arg(&dossier).spawn();
    }
}

fn ouvrir_fichier_excel(chemin_fichier: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let chemin_echappe = chemin_fichier.replace('\'', "''");
        let script = format!("Start-Process -FilePath '{}'", chemin_echappe);
        let statut = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        if statut.success() {
            return Ok(());
        }
        return Err("Impossible d'ouvrir le fichier Excel.".into());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(chemin_fichier)
            .status()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
