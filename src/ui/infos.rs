use crate::models::HorairesReference;
use crate::theme;
use chrono::{NaiveTime, Timelike};

pub struct InfosState {
    pub horaires: HorairesReference,
}

impl InfosState {
    pub fn new() -> Self {
        Self {
            horaires: HorairesReference::default(),
        }
    }
}

fn fmt_h(t: NaiveTime) -> String {
    t.format("%Hh%M").to_string()
}

fn decaler_exemple(t: NaiveTime, minutes: i32) -> NaiveTime {
    let secs = (t.num_seconds_from_midnight() as i32 + minutes * 60).clamp(0, 86_399) as u32;
    NaiveTime::from_num_seconds_from_midnight_opt(secs, 0).unwrap_or(t)
}

pub fn afficher(ui: &mut egui::Ui, state: &mut InfosState) {
    let h = state.horaires;
    let lim_m_arr = fmt_h(h.limite_matin_arrivee());
    let lim_m_sort = fmt_h(h.limite_matin_sortie());
    let lim_a_arr = fmt_h(h.limite_aprem_arrivee());
    let lim_a_sort = fmt_h(h.limite_aprem_sortie());

    ui.label(
        egui::RichText::new("Barème de notation")
            .size(26.0)
            .color(theme::PRIMAIRE)
            .strong(),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Règles appliquées au calcul du bilan mensuel selon vos horaires de référence.")
            .size(13.5)
            .color(theme::TEXTE_SECONDAIRE),
    );

    ui.add_space(28.0);
    titre_section(ui, "Principe général");
    ui.add_space(10.0);
    paragraphe(ui, "Chaque journée est notée sur 20 points.");
    ui.add_space(4.0);
    paragraphe(ui, "10 points pour la matinée, 10 points pour l'après-midi.");
    ui.add_space(4.0);
    paragraphe(ui, "La note du jour est la somme des deux.");
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Règle des 15 minutes : tolérance de +15 min maximum à l'arrivée, et départ autorisé au plus tôt 15 min avant la sortie.",
    );

    ui.add_space(28.0);
    titre_section(
        ui,
        &format!(
            "Matinée (10 points) - Référence : {} à {}",
            fmt_h(h.matin_arrivee),
            fmt_h(h.matin_sortie)
        ),
    );
    ui.add_space(10.0);
    ligne_regle(
        ui,
        "+ 5 points",
        theme::SUCCES,
        &format!("Arrivée à {} ou avant.", lim_m_arr),
    );
    ui.add_space(4.0);
    ligne_regle(
        ui,
        "0 point",
        theme::DANGER,
        &format!("Arrivée après {}.", lim_m_arr),
    );
    ui.add_space(6.0);
    ligne_regle(
        ui,
        "+ 5 points",
        theme::SUCCES,
        &format!("Départ à {} ou après.", lim_m_sort),
    );
    ui.add_space(4.0);
    ligne_regle(
        ui,
        "0 point",
        theme::DANGER,
        &format!("Départ avant {}.", lim_m_sort),
    );

    ui.add_space(28.0);
    titre_section(
        ui,
        &format!(
            "Après-midi (10 points) - Référence : {} à {}",
            fmt_h(h.aprem_arrivee),
            fmt_h(h.aprem_sortie)
        ),
    );
    ui.add_space(10.0);
    ligne_regle(
        ui,
        "+ 5 points",
        theme::SUCCES,
        &format!("Arrivée à {} ou avant.", lim_a_arr),
    );
    ui.add_space(4.0);
    ligne_regle(
        ui,
        "0 point",
        theme::DANGER,
        &format!("Arrivée après {}.", lim_a_arr),
    );
    ui.add_space(6.0);
    ligne_regle(
        ui,
        "+ 5 points",
        theme::SUCCES,
        &format!("Départ à {} ou après.", lim_a_sort),
    );
    ui.add_space(4.0);
    ligne_regle(
        ui,
        "0 point",
        theme::DANGER,
        &format!("Départ avant {}.", lim_a_sort),
    );

    let ex_ok = fmt_h(decaler_exemple(h.matin_arrivee, 5));
    let ex_tot = fmt_h(decaler_exemple(h.matin_arrivee, -30));
    let ex_retard = fmt_h(decaler_exemple(h.matin_arrivee, 30));
    let ex_midi = format!("{} et {}", fmt_h(h.matin_sortie), fmt_h(h.aprem_arrivee));
    let ex_soir = fmt_h(h.aprem_sortie);

    ui.add_space(28.0);
    titre_section(ui, "Exemple");
    ui.add_space(10.0);
    ligne_horaire(ui, &ex_ok, &ex_midi, &ex_soir, "= 20/20.");
    ui.add_space(4.0);
    ligne_horaire(ui, &ex_tot, &ex_midi, &ex_soir, "= 20/20.");
    ui.add_space(4.0);
    ligne_horaire(
        ui,
        &ex_retard,
        &ex_midi,
        &ex_soir,
        "= 15/20 (arrivée matin hors délai).",
    );

    ui.add_space(28.0);
    titre_section(ui, "Jours fériés");
    ui.add_space(10.0);
    paragraphe(ui, "Un jour férié retire la ou les périodes concernées du calcul.");
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Matin : seule la matinée est retirée. La note du jour reste sur 10, ramenée sur 20.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Après-midi : seul l'après-midi est retiré. Même principe.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Jour entier : la journée entière est exclue du calcul du bilan et du classement.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Le pointage est bloqué sur une période fériée dans la page Pointage.",
    );

    ui.add_space(28.0);
    titre_section(ui, "Congés");
    ui.add_space(10.0);
    paragraphe(
        ui,
        "Un congé couvre une plage de dates pour un membre, avec une période précise.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Trois périodes disponibles : jour entier, matin, après-midi.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Le bouton congé (icône) sur la page Pointage ouvre une fenêtre pour saisir la plage et la période.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Pendant un congé, le pointage est bloqué pour la période concernée uniquement.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Jour entier : la journée est entièrement exclue du bilan et du classement.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Matin : seule la matinée est exclue ; l'après-midi reste pointé et noté sur 10 ramené sur 20.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Après-midi : symétriquement, la matinée reste pointée et notée sur 10 ramené sur 20.",
    );
    ui.add_space(4.0);
    paragraphe_doux(
        ui,
        "Les jours de congé apparaissent en orange dans le bilan personnel.",
    );

    ui.add_space(28.0);
    titre_section(ui, "Note du jour (sur 20)");
    ui.add_space(10.0);
    paragraphe(
        ui,
        "Note du jour = note matin + note après-midi, hors périodes fériées et congés.",
    );

    ui.add_space(16.0);
    ligne_seuil(ui, "16 / 20 et plus", theme::SUCCES, "Bien");
    ui.add_space(8.0);
    ligne_seuil(ui, "10 à 15,9 / 20", theme::WARNING, "Moyen");
    ui.add_space(8.0);
    ligne_seuil(ui, "Moins de 10 / 20", theme::DANGER, "Mauvais");

    ui.add_space(40.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
        ui.label(
            egui::RichText::new("© Johanes-mg")
                .size(11.0)
                .color(theme::TEXTE_SECONDAIRE),
        );
    });
}

fn titre_section(ui: &mut egui::Ui, texte: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(texte)
                .size(16.0)
                .color(theme::PRIMAIRE)
                .strong(),
        );
        let largeur_dispo = ui.available_width();
        if largeur_dispo > 8.0 {
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(largeur_dispo - 10.0, 1.0),
                egui::Sense::hover(),
            );
            ui.painter().rect_filled(rect, 0.0, theme::BORDURE);
        }
    });
}

fn paragraphe(ui: &mut egui::Ui, texte: &str) {
    ui.label(egui::RichText::new(texte).size(13.5).color(theme::TEXTE));
}

fn paragraphe_doux(ui: &mut egui::Ui, texte: &str) {
    ui.label(
        egui::RichText::new(texte)
            .size(12.5)
            .color(theme::TEXTE_SECONDAIRE),
    );
}

fn ligne_regle(ui: &mut egui::Ui, gain: &str, couleur: egui::Color32, texte: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 5.0, couleur);
        ui.add_space(10.0);
        ui.add_sized(
            [90.0, 22.0],
            egui::Label::new(
                egui::RichText::new(gain)
                    .size(13.5)
                    .color(couleur)
                    .strong(),
            ),
        );
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(egui::RichText::new(texte).size(13.5).color(theme::TEXTE)).wrap(),
        );
    });
}

fn ligne_seuil(ui: &mut egui::Ui, seuil: &str, couleur: egui::Color32, texte: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 5.0, couleur);
        ui.add_space(10.0);
        ui.add_sized(
            [140.0, 22.0],
            egui::Label::new(
                egui::RichText::new(seuil)
                    .size(13.0)
                    .color(couleur)
                    .strong(),
            ),
        );
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(egui::RichText::new(texte).size(13.0).color(theme::TEXTE)).wrap(),
        );
    });
}

fn ligne_horaire(
    ui: &mut egui::Ui,
    arrivee_matin: &str,
    sortie_matin_et_aprem: &str,
    sortie_aprem: &str,
    conclusion: &str,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(arrivee_matin)
                .size(13.5)
                .color(theme::TEXTE),
        );
        ui.add_space(4.0);
        theme::image_ui(ui, "right.png", 16.0, 16.0);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(sortie_matin_et_aprem)
                .size(13.5)
                .color(theme::TEXTE),
        );
        ui.add_space(4.0);
        theme::image_ui(ui, "right.png", 16.0, 16.0);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(sortie_aprem)
                .size(13.5)
                .color(theme::TEXTE),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(conclusion)
                .size(13.5)
                .color(theme::TEXTE),
        );
    });
}
