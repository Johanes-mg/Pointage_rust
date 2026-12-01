use chrono::{NaiveDateTime, NaiveTime, Timelike};

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct Utilisateur {
    pub id: i64,
    pub nom_utilisateur: String,
    pub mot_de_passe_hash: String,
    pub sel: String,
    pub nom_complet: String,
    pub role: String,
    pub date_creation: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HorairesReference {
    pub matin_arrivee: NaiveTime,
    pub matin_sortie: NaiveTime,
    pub aprem_arrivee: NaiveTime,
    pub aprem_sortie: NaiveTime,
}

impl Default for HorairesReference {
    fn default() -> Self {
        Self {
            matin_arrivee: NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
            matin_sortie: NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
            aprem_arrivee: NaiveTime::from_hms_opt(14, 0, 0).unwrap(),
            aprem_sortie: NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
        }
    }
}

fn decaler_minutes(t: NaiveTime, minutes: i32) -> NaiveTime {
    let total = (t.num_seconds_from_midnight() as i32 + minutes * 60).clamp(0, 86_399) as u32;
    NaiveTime::from_num_seconds_from_midnight_opt(total, 0).unwrap_or(t)
}

impl HorairesReference {
    pub fn limite_matin_arrivee(&self) -> NaiveTime {
        decaler_minutes(self.matin_arrivee, 15)
    }

    pub fn limite_matin_sortie(&self) -> NaiveTime {
        decaler_minutes(self.matin_sortie, -15)
    }

    pub fn limite_aprem_arrivee(&self) -> NaiveTime {
        decaler_minutes(self.aprem_arrivee, 15)
    }

    pub fn limite_aprem_sortie(&self) -> NaiveTime {
        decaler_minutes(self.aprem_sortie, -15)
    }

    pub fn note_matin_arrivee_5(&self, t: NaiveTime) -> f64 {
        if t <= self.limite_matin_arrivee() {
            5.0
        } else {
            0.0
        }
    }

    pub fn note_matin_sortie_5(&self, t: NaiveTime) -> f64 {
        if t >= self.limite_matin_sortie() {
            5.0
        } else {
            0.0
        }
    }

    pub fn note_aprem_arrivee_5(&self, t: NaiveTime) -> f64 {
        if t <= self.limite_aprem_arrivee() {
            5.0
        } else {
            0.0
        }
    }

    pub fn note_aprem_sortie_5(&self, t: NaiveTime) -> f64 {
        if t >= self.limite_aprem_sortie() {
            5.0
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Personnel {
    pub id: i64,
    pub nom: String,
    pub prenom: String,
    pub matricule: Option<String>,
    pub telephone: Option<String>,
    pub adresse: Option<String>,
    pub email: Option<String>,
    pub statut: Option<String>,
    pub grade: Option<String>,
    pub situation_familiale: Option<String>,
    pub date_arrivee: Option<chrono::NaiveDate>,
}

impl Personnel {
    pub fn nom_complet(&self) -> String {
        format!("{} {}", self.nom, self.prenom).trim().to_string()
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct EnregistrementPointage {
    pub id: i64,
    pub personnel_id: i64,
    pub date_pointage: chrono::NaiveDate,
    pub matin_arrivee: Option<chrono::NaiveTime>,
    pub matin_sortie: Option<chrono::NaiveTime>,
    pub apres_midi_arrivee: Option<chrono::NaiveTime>,
    pub apres_midi_sortie: Option<chrono::NaiveTime>,
    pub observation: Option<String>,
    pub nom_complet: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct BilanPersonnel {
    pub nom: String,
    pub jours_presents: i64,
    pub matins_presents: i64,
    pub apres_midis_presents: i64,
    pub total_heures: f64,
    pub moyenne_arrivee: String,
}

#[derive(Debug, Clone, Default)]
pub struct Conge {
    pub id: i64,
    pub personnel_id: i64,
    pub date_debut: chrono::NaiveDate,
    pub date_fin: chrono::NaiveDate,
    pub periode: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MentionPonctualite {
    Absent,
    Bien,
    Moyen,
    Mauvais,
}
