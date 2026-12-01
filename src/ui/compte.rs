use crate::database::Database;
use crate::excel_export;
use crate::models::Utilisateur;
use crate::theme;
use chrono::{Datelike, Local};
use rfd::FileDialog;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct CompteState {
    pub nom_complet: String,
    pub nouveau_mdp: String,
    pub confirmation: String,
    pub whatsapp_numero: String,
    pub mois_bilan: u32,
    pub annee_bilan: i32,
    pub dernier_bilan_excel: Option<String>,
    pub message_profil: String,
    pub message_profil_ok: bool,
    pub message_mdp: String,
    pub message_mdp_ok: bool,
    pub message_whatsapp: String,
    pub message_whatsapp_ok: bool,
    pub whatsapp_notif_id: u64,
    pub message_bdd: String,
    pub message_bdd_ok: bool,
    pub import_effectue: bool,
    pub nom_complet_mis_a_jour: Option<String>,
}

impl CompteState {
    pub fn new(db: &Database, u: &Utilisateur) -> Self {
        let whatsapp_numero = db
            .get_parametre("WhatsappDestinataire")
            .ok()
            .flatten()
            .unwrap_or_default();
        let now = Local::now().date_naive();
        Self {
            nom_complet: u.nom_complet.clone(),
            nouveau_mdp: String::new(),
            confirmation: String::new(),
            whatsapp_numero,
            mois_bilan: now.month(),
            annee_bilan: now.year(),
            dernier_bilan_excel: None,
            message_profil: String::new(),
            message_profil_ok: true,
            message_mdp: String::new(),
            message_mdp_ok: true,
            message_whatsapp: String::new(),
            message_whatsapp_ok: true,
            whatsapp_notif_id: 0,
            message_bdd: String::new(),
            message_bdd_ok: true,
            import_effectue: false,
            nom_complet_mis_a_jour: None,
        }
    }
}

pub fn afficher(
    ui: &mut egui::Ui,
    db: &Database,
    utilisateur: &Utilisateur,
    state: &mut CompteState,
) {
    ui.add_space(8.0);

    let mut enter_profil = false;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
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
                    .desired_width(400.0)
                    .margin(egui::vec2(12.0, 9.0)),
            );
            if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                enter_profil = true;
            }
        });

        ui.add_space(16.0);

        ui.vertical(|ui| {
            ui.add_space(22.0);
            if theme::bouton_image_texte(
                ui,
                "enregistrer_compte.png",
                "Enregistrer",
                180.0,
                42.0,
            ) {
                enter_profil = true;
            }
        });
    });

    if enter_profil {
        let nom_propre = state.nom_complet.trim().to_string();
        if nom_propre.is_empty() {
            state.message_profil = "Le nom complet est obligatoire.".into();
            state.message_profil_ok = false;
        } else {
            match db.mettre_a_jour_nom_complet(utilisateur.id, &nom_propre) {
                Ok(_) => {
                    state.nom_complet = nom_propre.clone();
                    state.nom_complet_mis_a_jour = Some(nom_propre);
                    state.message_profil = "Profil mis à jour.".into();
                    state.message_profil_ok = true;
                }
                Err(e) => {
                    state.message_profil = format!("Erreur : {}", e);
                    state.message_profil_ok = false;
                }
            }
        }
    }

    ui.add_space(28.0);

    ui.label(
        egui::RichText::new("Changer le mot de passe")
            .size(15.0)
            .color(theme::PRIMAIRE)
            .strong(),
    );
    ui.add_space(10.0);
    theme::separateur(ui);
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        let largeur = (ui.available_width().min(820.0) - 12.0) / 2.0;

        ui.vertical(|ui| {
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
                    .password(false)
                    .desired_width(largeur)
                    .margin(egui::vec2(12.0, 9.0)),
            );
            if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ui.memory_mut(|m| m.request_focus(egui::Id::new("compte_confirmation")));
            }
        });

        ui.add_space(12.0);

        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Confirmer le nouveau mot de passe")
                    .size(12.0)
                    .color(theme::TEXTE_SECONDAIRE)
                    .strong(),
            );
            ui.add_space(4.0);
            let reponse = ui.add(
                egui::TextEdit::singleline(&mut state.confirmation)
                    .id(egui::Id::new("compte_confirmation"))
                    .password(false)
                    .desired_width(largeur)
                    .margin(egui::vec2(12.0, 9.0)),
            );
            if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                valider_mdp(db, utilisateur, state);
            }
        });
    });

    ui.add_space(16.0);

    if theme::bouton_image_texte(ui, "pass.png", "Changer le mot de passe", 280.0, 42.0) {
        valider_mdp(db, utilisateur, state);
    }

    ui.add_space(28.0);

    ui.label(
        egui::RichText::new("Paramètres")
            .size(15.0)
            .color(theme::PRIMAIRE)
            .strong(),
    );
    ui.add_space(10.0);
    theme::separateur(ui);
    ui.add_space(10.0);

    ui.label(
        egui::RichText::new("Envoyer le bilan à :")
            .size(13.0)
            .color(theme::PRIMAIRE)
            .strong(),
    );
    ui.add_space(8.0);

    let mut sauvegarder_whatsapp = false;

    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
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
                    .desired_width(280.0)
                    .margin(egui::vec2(12.0, 9.0)),
            );
            if reponse.changed() {
                sauvegarder_whatsapp = true;
            }
            if reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                sauvegarder_whatsapp = true;
            }
        });

        ui.add_space(12.0);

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
            egui::ComboBox::from_id_source("compte_mois_bilan")
                .selected_text(mois_label)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for (idx, nom_m) in mois_fr.iter().enumerate() {
                        ui.selectable_value(&mut state.mois_bilan, (idx + 1) as u32, *nom_m);
                    }
                });
        });

        ui.add_space(12.0);

        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Année")
                    .size(12.0)
                    .color(theme::TEXTE_SECONDAIRE)
                    .strong(),
            );
            ui.add_space(4.0);
            ui.add(
                egui::DragValue::new(&mut state.annee_bilan)
                    .range(2000..=2100)
                    .speed(1),
            );
        });
    });

    if sauvegarder_whatsapp {
        let _ = db.set_parametre("WhatsappDestinataire", state.whatsapp_numero.trim());
    }

    ui.add_space(10.0);

    let mut ouvrir_excel_clique: Option<String> = None;

    ui.horizontal_wrapped(|ui| {
        if theme::bouton_image_texte_bleu(ui, "envoyer.png", "Envoyer sur WhatsApp", 220.0, 42.0) {
            envoyer_bilan_whatsapp(db, utilisateur, state);
        }

        if let Some(ref chemin) = state.dernier_bilan_excel {
            ui.add_space(10.0);
            if theme::bouton_image_texte(ui, "exporter.png", "Ouvrir le fichier Excel", 210.0, 42.0)
            {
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

    ui.add_space(28.0);

    theme::separateur(ui);
    ui.add_space(10.0);

    ui.label(
        egui::RichText::new("Base de données de ce compte :")
            .size(12.0)
            .color(theme::TEXTE_SECONDAIRE)
            .strong(),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(db.chemin_base_actuel())
            .size(11.5)
            .color(theme::TEXTE),
    );
    ui.add_space(14.0);

    ui.horizontal(|ui| {
        if theme::bouton_image_texte(ui, "exporter.png", "Exporter la base (.db)", 280.0, 42.0) {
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
                        state.message_bdd = format!("Base exportee : {}", chemin.display());
                        state.message_bdd_ok = true;
                    }
                    Err(e) => {
                        state.message_bdd = format!("Erreur : {}", e);
                        state.message_bdd_ok = false;
                    }
                }
            }
        }
        ui.add_space(12.0);
        if theme::bouton_image_texte(ui, "ajouter.png", "Importer une base (.db)", 280.0, 42.0) {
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
                        state.message_bdd =
                            "Données importées avec succès. Votre compte est conservé.".into();
                        state.message_bdd_ok = true;
                        state.import_effectue = true;
                    }
                    Err(e) => {
                        state.message_bdd = format!("Erreur : {}", e);
                        state.message_bdd_ok = false;
                    }
                }
            }
        }
    });

    ui.add_space(12.0);
    ui.label(
        egui::RichText::new(
            "L'import fusionne les données de travail sans remplacer votre base : les employés, pointages, congés, jours fériés et paramètres manquants sont ajoutés. Les doublons sont conservés une seule fois. Votre compte et vos identifiants restent privés et ne sont jamais importés.",
        )
        .size(11.5)
        .color(theme::TEXTE_SECONDAIRE),
    );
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
