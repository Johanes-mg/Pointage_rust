use crate::database::{Database, ExportSnapshot};
use crate::models::{BilanPersonnel, EnregistrementPointage};
use chrono::NaiveDate;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use std::collections::HashMap;
use std::path::PathBuf;

fn preparer_bilan_classe<'a>(snapshot: &'a ExportSnapshot) -> Vec<(usize, &'a BilanPersonnel, f64)> {
    let mut notes_par_nom: HashMap<&str, f64> = HashMap::new();
    for (nom, note, _) in &snapshot.classement {
        notes_par_nom.insert(nom.as_str(), *note);
    }

    let mut lignes: Vec<(&'a BilanPersonnel, f64)> = snapshot
        .bilan
        .iter()
        .map(|b| {
            let note = notes_par_nom.get(b.nom.as_str()).copied().unwrap_or(0.0);
            (b, note)
        })
        .collect();

    lignes.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.0.jours_presents.cmp(&a.0.jours_presents))
            .then(a.0.nom.cmp(&b.0.nom))
    });

    lignes
        .into_iter()
        .enumerate()
        .map(|(idx, (b, note))| (idx + 1, b, note))
        .collect()
}

pub fn exporter_tout(
    db: &Database,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<String, String> {
    if debut > fin {
        return Err("La date de début doit être antérieure ou égale à la date de fin.".into());
    }

    let dossier = dossier_exports()?;
    let periode = if debut == fin {
        debut.format("%Y-%m-%d").to_string()
    } else {
        format!("{}_{}", debut.format("%Y-%m-%d"), fin.format("%Y-%m-%d"))
    };
    let horodatage = chrono::Local::now().format("%Y%m%d_%H%M%S_%f").to_string();
    let chemin = dossier.join(format!(
        "pointage_{}_{}_{}.xlsx",
        periode,
        horodatage,
        std::process::id()
    ));

    let snapshot = db.exporter_snapshot(debut, fin)?;
    let bilan_classe = preparer_bilan_classe(&snapshot);

    let mut matricules_par_id: HashMap<i64, String> = HashMap::new();
    let mut identites_par_id: HashMap<i64, (String, String)> = HashMap::new();
    for p in &snapshot.personnel {
        identites_par_id.insert(p.id, (p.nom.clone(), p.prenom.clone()));
        if let Some(m) = &p.matricule {
            if !m.trim().is_empty() {
                matricules_par_id.insert(p.id, m.trim().to_string());
            }
        }
    }
    let mut noms_par_id: HashMap<i64, String> = HashMap::new();
    for p in &snapshot.personnel {
        noms_par_id.insert(p.id, p.nom_complet());
    }

    let mut wb = Workbook::new();
    let entete = format_entete();
    let centre = Format::new().set_align(FormatAlign::Center);
    let note_fmt = Format::new()
        .set_align(FormatAlign::Center)
        .set_num_format("0.0");

    let ws = wb.add_worksheet();
    ws.set_name("Bilan").map_err(|e| e.to_string())?;
    let headers = [
        "RANG",
        "PERSONNE",
        "MOYENNE /20",
        "JOURS PRÉSENT",
        "MATINS",
        "APRÈS-MIDIS",
        "TOTAL HEURES",
        "ARRIVÉE MOYENNE",
    ];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(0, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }
    for (i, (rang, b, note)) in bilan_classe.iter().enumerate() {
        let r = (i + 1) as u32;
        ws.write_with_format(r, 0, *rang as u32, &centre)
            .map_err(|e| e.to_string())?;
        ws.write(r, 1, &b.nom).map_err(|e| e.to_string())?;
        ws.write_with_format(r, 2, (*note * 10.0).round() / 10.0, &note_fmt)
            .map_err(|e| e.to_string())?;
        ws.write(r, 3, b.jours_presents).map_err(|e| e.to_string())?;
        ws.write(r, 4, b.matins_presents).map_err(|e| e.to_string())?;
        ws.write(r, 5, b.apres_midis_presents).map_err(|e| e.to_string())?;
        ws.write(r, 6, (b.total_heures * 100.0).round() / 100.0)
            .map_err(|e| e.to_string())?;
        ws.write(r, 7, &b.moyenne_arrivee).map_err(|e| e.to_string())?;
    }
    ws.autofit();

    let ws = wb.add_worksheet();
    ws.set_name("Notation").map_err(|e| e.to_string())?;
    let headers = ["RANG", "PERSONNE", "MOYENNE /20", "JOURS ÉVALUÉS"];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(0, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }
    for (i, c) in snapshot.classement.iter().enumerate() {
        let r = (i + 1) as u32;
        ws.write_with_format(r, 0, (i + 1) as u32, &centre)
            .map_err(|e| e.to_string())?;
        ws.write(r, 1, &c.0).map_err(|e| e.to_string())?;
        ws.write_with_format(r, 2, (c.1 * 10.0).round() / 10.0, &note_fmt)
            .map_err(|e| e.to_string())?;
        ws.write(r, 3, c.2 as u32).map_err(|e| e.to_string())?;
    }
    ws.autofit();

    let ws = wb.add_worksheet();
    ws.set_name("Pointages").map_err(|e| e.to_string())?;
    let headers = [
        "MATRICULE", "NOM", "PRÉNOM", "DATE", "STATUT", "MATIN ARRIVÉE", "MATIN SORTIE",
        "APRÈS-MIDI ARRIVÉE", "APRÈS-MIDI SORTIE", "TOTAL HEURES", "OBSERVATION",
    ];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(0, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }
    for (i, pt) in snapshot.pointages.iter().enumerate() {
        let r = (i + 1) as u32;
        let (n, p) = identites_par_id.get(&pt.personnel_id).cloned().unwrap_or_default();
        let matricule = matricules_par_id.get(&pt.personnel_id).cloned().unwrap_or_default();
        let date_key = pt.date_pointage.format("%Y-%m-%d").to_string();
        let statut = match snapshot.feries.get(&date_key) {
            Some(periodes) => {
                let jour_entier = periodes.iter().any(|x| x == "jour");
                let matin = periodes.iter().any(|x| x == "matin");
                let aprem = periodes.iter().any(|x| x == "aprem");
                if jour_entier || (matin && aprem) {
                    "férié (jour entier)".to_string()
                } else {
                    let mut parts: Vec<&str> = Vec::new();
                    if matin {
                        parts.push("matin");
                    }
                    if aprem {
                        parts.push("aprem");
                    }
                    format!("férié {}", parts.join(" + "))
                }
            }
            None => String::new(),
        };

        ws.write(r, 0, matricule).map_err(|e| e.to_string())?;
        ws.write(r, 1, n).map_err(|e| e.to_string())?;
        ws.write(r, 2, p).map_err(|e| e.to_string())?;
        ws.write(r, 3, pt.date_pointage.format("%d/%m/%Y").to_string())
            .map_err(|e| e.to_string())?;
        ws.write(r, 4, statut).map_err(|e| e.to_string())?;
        ws.write(r, 5, fmt_h(pt.matin_arrivee)).map_err(|e| e.to_string())?;
        ws.write(r, 6, fmt_h(pt.matin_sortie)).map_err(|e| e.to_string())?;
        ws.write(r, 7, fmt_h(pt.apres_midi_arrivee))
            .map_err(|e| e.to_string())?;
        ws.write(r, 8, fmt_h(pt.apres_midi_sortie))
            .map_err(|e| e.to_string())?;
        ws.write(r, 9, (total_jour(pt) * 100.0).round() / 100.0)
            .map_err(|e| e.to_string())?;
        ws.write(r, 10, pt.observation.as_deref().unwrap_or(""))
            .map_err(|e| e.to_string())?;
    }
    ws.autofit();

    let ws = wb.add_worksheet();
    ws.set_name("Personnel").map_err(|e| e.to_string())?;
    let headers = [
        "MATRICULE", "NOM", "PRÉNOM", "STATUT", "GRADE", "DATE ARRIVÉE",
    ];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(0, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }
    for (i, p) in snapshot.personnel.iter().enumerate() {
        let r = (i + 1) as u32;
        ws.write(r, 0, p.matricule.as_deref().unwrap_or(""))
            .map_err(|e| e.to_string())?;
        ws.write(r, 1, &p.nom).map_err(|e| e.to_string())?;
        ws.write(r, 2, &p.prenom).map_err(|e| e.to_string())?;
        ws.write(r, 3, p.statut.as_deref().unwrap_or(""))
            .map_err(|e| e.to_string())?;
        ws.write(r, 4, p.grade.as_deref().unwrap_or(""))
            .map_err(|e| e.to_string())?;
        ws.write(
            r,
            5,
            p.date_arrivee
                .map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default(),
        )
        .map_err(|e| e.to_string())?;
    }
    ws.autofit();

    let ws = wb.add_worksheet();
    ws.set_name("Jours fériés").map_err(|e| e.to_string())?;
    let headers = ["DATE", "PÉRIODE"];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(0, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }
    let mut feries_tries: Vec<_> = snapshot.feries.iter().collect();
    feries_tries.sort_by(|a, b| a.0.cmp(b.0));
    let mut ligne_ferie = 1_u32;
    for (date, periodes) in feries_tries {
        let jour = periodes.iter().any(|p| p == "jour");
        let matin = periodes.iter().any(|p| p == "matin");
        let aprem = periodes.iter().any(|p| p == "aprem");
        let libelle = if jour || (matin && aprem) {
            "Jour entier".to_string()
        } else if matin {
            "Matin".to_string()
        } else if aprem {
            "Après-midi".to_string()
        } else {
            "Non défini".to_string()
        };
        let date_affichee = NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .map_err(|e| format!("Date de jour férié invalide dans la base : {}", e))?
            .format("%d/%m/%Y")
            .to_string();
        ws.write(ligne_ferie, 0, date_affichee)
            .map_err(|e| e.to_string())?;
        ws.write(ligne_ferie, 1, libelle).map_err(|e| e.to_string())?;
        ligne_ferie += 1;
    }
    ws.autofit();

    let ws = wb.add_worksheet();
    ws.set_name("Congés").map_err(|e| e.to_string())?;
    let headers = ["PERSONNE", "DATE DÉBUT", "DATE FIN", "PÉRIODE", "DURÉE (jours)"];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(0, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }
    for (i, c) in snapshot.conges.iter().enumerate() {
        let r = (i + 1) as u32;
        let nom = noms_par_id.get(&c.personnel_id).cloned().unwrap_or_default();
        let nombre_jours = (c.date_fin - c.date_debut).num_days() + 1;
        let coefficient = if c.periode == "jour" { 1.0 } else { 0.5 };
        let duree = nombre_jours as f64 * coefficient;
        let libelle_periode = match c.periode.as_str() {
            "matin" => "Matin",
            "aprem" => "Après-midi",
            _ => "Jour entier",
        };
        ws.write(r, 0, nom).map_err(|e| e.to_string())?;
        ws.write(r, 1, c.date_debut.format("%d/%m/%Y").to_string())
            .map_err(|e| e.to_string())?;
        ws.write(r, 2, c.date_fin.format("%d/%m/%Y").to_string())
            .map_err(|e| e.to_string())?;
        ws.write(r, 3, libelle_periode).map_err(|e| e.to_string())?;
        ws.write(r, 4, duree).map_err(|e| e.to_string())?;
    }
    ws.autofit();

    let ws = wb.add_worksheet();
    ws.set_name("Période").map_err(|e| e.to_string())?;
    ws.write(0, 0, "Service").map_err(|e| e.to_string())?;
    ws.write(0, 1, &snapshot.nom_entreprise).map_err(|e| e.to_string())?;
    ws.write(1, 0, "Du").map_err(|e| e.to_string())?;
    ws.write(1, 1, debut.format("%d/%m/%Y").to_string())
        .map_err(|e| e.to_string())?;
    ws.write(2, 0, "Au").map_err(|e| e.to_string())?;
    ws.write(2, 1, fin.format("%d/%m/%Y").to_string())
        .map_err(|e| e.to_string())?;
    ws.write(3, 0, "Exporté le").map_err(|e| e.to_string())?;
    ws.write(
        3,
        1,
        chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),
    )
    .map_err(|e| e.to_string())?;
    ws.autofit();

    sauvegarder_classeur(&mut wb, &dossier, &chemin)
}

pub fn exporter_bilan_mensuel(
    db: &Database,
    annee: i32,
    mois: u32,
    nom_complet_user: &str,
) -> Result<String, String> {
    let debut = NaiveDate::from_ymd_opt(annee, mois, 1)
        .ok_or_else(|| "Année ou mois invalide.".to_string())?;
    let fin_jour = jours_dans_mois(annee, mois);
    let fin = NaiveDate::from_ymd_opt(annee, mois, fin_jour)
        .ok_or_else(|| "Année ou mois invalide.".to_string())?;

    let mois_fichier = [
        "Janvier", "Fevrier", "Mars", "Avril", "Mai", "Juin", "Juillet", "Aout",
        "Septembre", "Octobre", "Novembre", "Decembre",
    ];
    let mois_affichage = [
        "Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août",
        "Septembre", "Octobre", "Novembre", "Décembre",
    ];
    let idx = (mois.saturating_sub(1) as usize).min(11);
    let nom_propre = nettoyer_nom_fichier(nom_complet_user);
    let nom_base = if nom_propre.is_empty() {
        format!("Bilan_{}_{:04}", mois_fichier[idx], annee)
    } else {
        format!("{}_{}_{:04}", nom_propre, mois_fichier[idx], annee)
    };

    let dossier = dossier_exports()?;
    let chemin = dossier.join(format!("{}.xlsx", nom_base));
    let snapshot = db.exporter_snapshot(debut, fin)?;
    let bilan_classe = preparer_bilan_classe(&snapshot);

    let mut wb = Workbook::new();
    let entete = format_entete();
    let titre_fmt = Format::new().set_bold().set_font_color(Color::RGB(0x152B54));
    let centre = Format::new().set_align(FormatAlign::Center);
    let note_fmt = Format::new()
        .set_align(FormatAlign::Center)
        .set_num_format("0.0");

    let ws = wb.add_worksheet();
    ws.set_name("Bilan").map_err(|e| e.to_string())?;

    ws.write_with_format(
        0,
        0,
        format!("Bilan mensuel - {} {:04}", mois_affichage[idx], annee),
        &titre_fmt,
    )
    .map_err(|e| e.to_string())?;
    ws.write(0, 3, format!("Service : {}", snapshot.nom_entreprise))
        .map_err(|e| e.to_string())?;
    ws.write(0, 5, format!("Responsable : {}", nom_complet_user.trim()))
        .map_err(|e| e.to_string())?;

    let headers = [
        "RANG",
        "PERSONNE",
        "MOYENNE /20",
        "JOURS PRÉSENT",
        "MATINS",
        "APRÈS-MIDIS",
        "TOTAL HEURES",
        "ARRIVÉE MOYENNE",
    ];
    for (i, h) in headers.iter().enumerate() {
        ws.write_with_format(2, i as u16, *h, &entete)
            .map_err(|e| e.to_string())?;
    }

    for (i, (rang, b, note)) in bilan_classe.iter().enumerate() {
        let r = (i + 3) as u32;
        ws.write_with_format(r, 0, *rang as u32, &centre)
            .map_err(|e| e.to_string())?;
        ws.write(r, 1, &b.nom).map_err(|e| e.to_string())?;
        ws.write_with_format(r, 2, (*note * 10.0).round() / 10.0, &note_fmt)
            .map_err(|e| e.to_string())?;
        ws.write(r, 3, b.jours_presents).map_err(|e| e.to_string())?;
        ws.write(r, 4, b.matins_presents).map_err(|e| e.to_string())?;
        ws.write(r, 5, b.apres_midis_presents).map_err(|e| e.to_string())?;
        ws.write(r, 6, (b.total_heures * 100.0).round() / 100.0)
            .map_err(|e| e.to_string())?;
        ws.write(r, 7, &b.moyenne_arrivee).map_err(|e| e.to_string())?;
    }
    ws.autofit();

    sauvegarder_classeur(&mut wb, &dossier, &chemin)
}

fn dossier_exports() -> Result<PathBuf, String> {
    let base_documents = std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Documents"))
        .or_else(|| {
            directories::UserDirs::new().and_then(|d| d.document_dir().map(|p| p.to_path_buf()))
        })
        .ok_or("Impossible de trouver le dossier Documents")?;
    let dossier = base_documents.join("Pointage Exports");
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    Ok(dossier)
}

fn format_entete() -> Format {
    Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x152B54))
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin)
}

fn sauvegarder_classeur(
    wb: &mut Workbook,
    dossier: &PathBuf,
    chemin: &PathBuf,
) -> Result<String, String> {
    let nom_final = chemin
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nom de fichier Excel invalide.".to_string())?;
    let suffixe = chrono::Local::now().format("%Y%m%d_%H%M%S_%f").to_string();
    let chemin_temp = dossier.join(format!(".{}.{}.tmp.xlsx", nom_final, suffixe));

    if let Err(e) = wb.save(&chemin_temp) {
        let _ = std::fs::remove_file(&chemin_temp);
        return Err(format!("Création du fichier Excel impossible : {}", e));
    }

    if chemin.exists() {
        let _ = std::fs::remove_file(chemin);
    }

    if let Err(e) = std::fs::rename(&chemin_temp, chemin) {
        let _ = std::fs::remove_file(&chemin_temp);
        return Err(format!("Finalisation du fichier Excel impossible : {}", e));
    }

    Ok(chemin.to_string_lossy().to_string())
}

fn nettoyer_nom_fichier(texte: &str) -> String {
    let mut out = String::new();
    let mut dernier_underscore = false;
    for ch in texte.trim().chars() {
        let normalise = match ch {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => Some('a'),
            'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' => Some('A'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'É' | 'È' | 'Ê' | 'Ë' => Some('E'),
            'î' | 'ï' | 'ì' | 'í' => Some('i'),
            'Î' | 'Ï' | 'Ì' | 'Í' => Some('I'),
            'ô' | 'ö' | 'ò' | 'ó' | 'õ' => Some('o'),
            'Ô' | 'Ö' | 'Ò' | 'Ó' | 'Õ' => Some('O'),
            'ù' | 'û' | 'ü' | 'ú' => Some('u'),
            'Ù' | 'Û' | 'Ü' | 'Ú' => Some('U'),
            'ç' => Some('c'),
            'Ç' => Some('C'),
            'ñ' => Some('n'),
            'Ñ' => Some('N'),
            c if c.is_ascii_alphanumeric() => Some(c),
            ' ' | '-' | '_' => Some('_'),
            _ => None,
        };
        if let Some(c) = normalise {
            if c == '_' {
                if !dernier_underscore && !out.is_empty() {
                    out.push('_');
                    dernier_underscore = true;
                }
            } else {
                out.push(c);
                dernier_underscore = false;
            }
        }
    }
    out.trim_matches('_').to_string()
}

fn fmt_h(t: Option<chrono::NaiveTime>) -> String {
    t.map(|x| x.format("%H:%M").to_string()).unwrap_or_default()
}

fn total_jour(pt: &EnregistrementPointage) -> f64 {
    let mut secs: i64 = 0;
    if let (Some(a), Some(s)) = (pt.matin_arrivee, pt.matin_sortie) {
        if s >= a {
            secs += (s - a).num_seconds();
        }
    }
    if let (Some(a), Some(s)) = (pt.apres_midi_arrivee, pt.apres_midi_sortie) {
        if s >= a {
            secs += (s - a).num_seconds();
        }
    }
    if secs <= 0 {
        0.0
    } else {
        secs as f64 / 3600.0
    }
}

fn jours_dans_mois(annee: i32, mois: u32) -> u32 {
    match mois {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (annee % 4 == 0 && annee % 100 != 0) || annee % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}
