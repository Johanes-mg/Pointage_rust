use crate::models::*;
use crate::securite;
use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};
use rusqlite::{params, types::Type, Connection, OptionalExtension};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

pub struct Database {
    dossier: PathBuf,
    utilisateur_courant: RefCell<Option<String>>,
    conn: RefCell<Option<Connection>>,
    chemin_actif: RefCell<Option<PathBuf>>,
}

pub struct ExportSnapshot {
    pub personnel: Vec<Personnel>,
    pub pointages: Vec<EnregistrementPointage>,
    pub bilan: Vec<BilanPersonnel>,
    pub classement: Vec<(String, f64, usize)>,
    pub feries: HashMap<String, Vec<String>>,
    pub conges: Vec<Conge>,
    pub nom_entreprise: String,
}

fn convertir_date_sql(valeur: &str, index: usize) -> rusqlite::Result<NaiveDate> {
    NaiveDate::parse_from_str(valeur, "%Y-%m-%d").map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(e))
    })
}

fn convertir_heure_sql(
    valeur: Option<String>,
    index: usize,
) -> rusqlite::Result<Option<NaiveTime>> {
    match valeur {
        None => Ok(None),
        Some(s) => {
            let heure = NaiveTime::parse_from_str(&s, "%H:%M:%S")
                .or_else(|_| NaiveTime::parse_from_str(&s, "%H:%M"))
                .map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(e))
                })?;
            Ok(Some(heure))
        }
    }
}

#[allow(dead_code)]
pub fn note_matin_arrivee_5(t: NaiveTime) -> f64 {
    HorairesReference::default().note_matin_arrivee_5(t)
}

#[allow(dead_code)]
pub fn note_matin_sortie_5(t: NaiveTime) -> f64 {
    HorairesReference::default().note_matin_sortie_5(t)
}

#[allow(dead_code)]
pub fn note_aprem_arrivee_5(t: NaiveTime) -> f64 {
    HorairesReference::default().note_aprem_arrivee_5(t)
}

#[allow(dead_code)]
pub fn note_aprem_sortie_5(t: NaiveTime) -> f64 {
    HorairesReference::default().note_aprem_sortie_5(t)
}

impl Database {
    pub fn new() -> Result<Self, String> {
        let base = directories::ProjectDirs::from("mg", "Johanes", "Pointage")
            .ok_or("Impossible de determiner le dossier de donnees")?;
        let dossier = base.data_dir().to_path_buf();
        Ok(Self {
            dossier,
            utilisateur_courant: RefCell::new(None),
            conn: RefCell::new(None),
            chemin_actif: RefCell::new(None),
        })
    }

    pub fn init_dossier(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.dossier).map_err(|e| e.to_string())
    }

    pub fn normaliser_utilisateur(nom: &str) -> String {
        nom.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    }

    pub fn nom_base_pour(nom_utilisateur: &str) -> String {
        let normalise = Self::normaliser_utilisateur(nom_utilisateur);
        let normalise = if normalise.is_empty() {
            "utilisateur".to_string()
        } else {
            normalise
        };
        format!("pointage_{}.db", normalise)
    }

    pub fn chemin_pour(&self, nom_utilisateur: &str) -> PathBuf {
        self.dossier.join(Self::nom_base_pour(nom_utilisateur))
    }

    pub fn lister_bases(&self) -> Result<Vec<String>, String> {
        let mut resultats = Vec::new();
        if !self.dossier.exists() {
            return Ok(resultats);
        }
        let entries = std::fs::read_dir(&self.dossier).map_err(|e| e.to_string())?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(nom) = path.file_name().and_then(|s| s.to_str()) {
                if nom.starts_with("pointage_") && nom.ends_with(".db") {
                    if let Some(stem) = nom
                        .strip_prefix("pointage_")
                        .and_then(|s| s.strip_suffix(".db"))
                    {
                        resultats.push(stem.to_string());
                    }
                }
            }
        }
        Ok(resultats)
    }

    pub fn ouvrir_session(&self, nom_utilisateur: &str) -> Result<(), String> {
        let normalise = Self::normaliser_utilisateur(nom_utilisateur);
        if normalise.is_empty() {
            return Err("Nom d'utilisateur invalide".into());
        }
        let chemin = self.chemin_pour(nom_utilisateur);

        let conn = Connection::open(&chemin).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -8000;
             PRAGMA mmap_size = 268435456;",
        )
        .map_err(|e| e.to_string())?;

        Self::creer_tables(&conn)?;
        Self::migrer_tables(&conn)?;
        Self::migrer_utilisateurs(&conn)?;

        *self.utilisateur_courant.borrow_mut() = Some(normalise);
        *self.conn.borrow_mut() = Some(conn);
        *self.chemin_actif.borrow_mut() = Some(chemin);
        Ok(())
    }

    pub fn fermer_session(&self) {
        *self.utilisateur_courant.borrow_mut() = None;
        *self.conn.borrow_mut() = None;
        *self.chemin_actif.borrow_mut() = None;
    }

    pub fn chemin_base_actuel(&self) -> String {
        self.chemin_actif
            .borrow()
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    fn with_conn<F, R>(&self, f: F) -> Result<R, String>
    where
        F: FnOnce(&Connection) -> Result<R, String>,
    {
        let emprunt = self.conn.borrow();
        let conn = emprunt
            .as_ref()
            .ok_or_else(|| "Aucune session ouverte".to_string())?;
        f(conn)
    }

    fn creer_tables(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS Utilisateur (
                Id INTEGER PRIMARY KEY AUTOINCREMENT,
                NomUtilisateur TEXT NOT NULL UNIQUE,
                MotDePasseHash TEXT NOT NULL,
                Sel TEXT NOT NULL,
                NomComplet TEXT NOT NULL,
                Role TEXT NOT NULL DEFAULT 'operateur',
                DateCreation TEXT DEFAULT (datetime('now','localtime'))
            );
            CREATE TABLE IF NOT EXISTS Personnel (
                Id INTEGER PRIMARY KEY AUTOINCREMENT,
                Nom TEXT NOT NULL,
                Prenom TEXT NOT NULL,
                Matricule TEXT,
                Telephone TEXT,
                Adresse TEXT,
                Email TEXT,
                Statut TEXT,
                Grade TEXT,
                SituationFamiliale TEXT,
                DateArrivee TEXT
            );
            CREATE TABLE IF NOT EXISTS EnregistrementPointage (
                Id INTEGER PRIMARY KEY AUTOINCREMENT,
                PersonnelId INTEGER NOT NULL,
                DatePointage TEXT NOT NULL,
                MatinArrivee TEXT,
                MatinSortie TEXT,
                ApresMidiArrivee TEXT,
                ApresMidiSortie TEXT,
                Observation TEXT,
                FOREIGN KEY (PersonnelId) REFERENCES Personnel(Id) ON DELETE CASCADE,
                UNIQUE (PersonnelId, DatePointage)
            );
            CREATE TABLE IF NOT EXISTS JourFerie (
                Id INTEGER PRIMARY KEY AUTOINCREMENT,
                DatePointage TEXT NOT NULL,
                Periode TEXT NOT NULL CHECK (Periode IN ('jour','matin','aprem')),
                UNIQUE (DatePointage, Periode)
            );
            CREATE TABLE IF NOT EXISTS Conge (
                Id INTEGER PRIMARY KEY AUTOINCREMENT,
                PersonnelId INTEGER NOT NULL,
                DateDebut TEXT NOT NULL,
                DateFin TEXT NOT NULL,
                Periode TEXT NOT NULL DEFAULT 'jour' CHECK (Periode IN ('jour','matin','aprem')),
                FOREIGN KEY (PersonnelId) REFERENCES Personnel(Id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS Parametre (
                Cle TEXT PRIMARY KEY,
                Valeur TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_pointage_date ON EnregistrementPointage(DatePointage);
            CREATE INDEX IF NOT EXISTS idx_pointage_personnel ON EnregistrementPointage(PersonnelId);
            CREATE INDEX IF NOT EXISTS idx_pointage_perso_date ON EnregistrementPointage(PersonnelId, DatePointage);
            CREATE INDEX IF NOT EXISTS idx_personnel_nom ON Personnel(Nom, Prenom);
            CREATE INDEX IF NOT EXISTS idx_ferie_date ON JourFerie(DatePointage);
            CREATE INDEX IF NOT EXISTS idx_conge_personnel ON Conge(PersonnelId);
            CREATE INDEX IF NOT EXISTS idx_conge_dates ON Conge(DateDebut, DateFin);
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('NomEntreprise','Pointage');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('WhatsappDestinataire','');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireMatinArrivee','08:00');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireMatinSortie','12:00');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireApremArrivee','14:00');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireApremSortie','16:00');",
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn migrer_tables(conn: &Connection) -> Result<(), String> {
        let index_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type='index'
                   AND name='idx_pointage_unique'
                   AND tbl_name='EnregistrementPointage'
                   AND sql IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        if index_existe == 0 {
            let contrainte_ok: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master
                     WHERE type='table'
                       AND name='EnregistrementPointage'
                       AND sql LIKE '%UNIQUE (PersonnelId, DatePointage)%'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;

            if contrainte_ok == 0 {
                conn.execute_batch(
                    "CREATE UNIQUE INDEX IF NOT EXISTS idx_pointage_unique
                     ON EnregistrementPointage(PersonnelId, DatePointage);",
                )
                .map_err(|e| format!("Migration des pointages impossible (doublons éventuels) : {}", e))?;
            }
        }

        let ferie_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='JourFerie'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if ferie_existe == 0 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS JourFerie (
                    Id INTEGER PRIMARY KEY AUTOINCREMENT,
                    DatePointage TEXT NOT NULL,
                    Periode TEXT NOT NULL CHECK (Periode IN ('jour','matin','aprem')),
                    UNIQUE (DatePointage, Periode)
                );
                CREATE INDEX IF NOT EXISTS idx_ferie_date ON JourFerie(DatePointage);",
            )
            .map_err(|e| e.to_string())?;
        }

        let date_arrivee_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('Personnel') WHERE name = 'DateArrivee'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if date_arrivee_existe == 0 {
            conn.execute_batch("ALTER TABLE Personnel ADD COLUMN DateArrivee TEXT;")
                .map_err(|e| e.to_string())?;
        }

        let conge_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='Conge'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if conge_existe == 0 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS Conge (
                    Id INTEGER PRIMARY KEY AUTOINCREMENT,
                    PersonnelId INTEGER NOT NULL,
                    DateDebut TEXT NOT NULL,
                    DateFin TEXT NOT NULL,
                    Periode TEXT NOT NULL DEFAULT 'jour' CHECK (Periode IN ('jour','matin','aprem')),
                    FOREIGN KEY (PersonnelId) REFERENCES Personnel(Id) ON DELETE CASCADE
                );
                CREATE INDEX IF NOT EXISTS idx_conge_personnel ON Conge(PersonnelId);
                CREATE INDEX IF NOT EXISTS idx_conge_dates ON Conge(DateDebut, DateFin);",
            )
            .map_err(|e| e.to_string())?;
        } else {
            let periode_existe: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('Conge') WHERE name = 'Periode'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if periode_existe == 0 {
                conn.execute_batch(
                    "ALTER TABLE Conge ADD COLUMN Periode TEXT NOT NULL DEFAULT 'jour';",
                )
                .map_err(|e| e.to_string())?;
            }
        }

        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_pointage_date ON EnregistrementPointage(DatePointage);
             CREATE INDEX IF NOT EXISTS idx_pointage_personnel ON EnregistrementPointage(PersonnelId);
             CREATE INDEX IF NOT EXISTS idx_pointage_perso_date ON EnregistrementPointage(PersonnelId, DatePointage);
             CREATE INDEX IF NOT EXISTS idx_personnel_nom ON Personnel(Nom, Prenom);
             CREATE INDEX IF NOT EXISTS idx_ferie_date ON JourFerie(DatePointage);
             CREATE INDEX IF NOT EXISTS idx_conge_personnel ON Conge(PersonnelId);
             CREATE INDEX IF NOT EXISTS idx_conge_dates ON Conge(DateDebut, DateFin);
             INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('NomEntreprise','Pointage');
             INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('WhatsappDestinataire','');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireMatinArrivee','08:00');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireMatinSortie','12:00');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireApremArrivee','14:00');
            INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('HoraireApremSortie','16:00');",
        )
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    fn migrer_utilisateurs(conn: &Connection) -> Result<(), String> {
        let mut stmt = conn
            .prepare("SELECT Id, NomUtilisateur FROM Utilisateur ORDER BY Id")
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut lignes: Vec<(i64, String)> = Vec::new();
        for item in iter {
            lignes.push(item.map_err(|e| e.to_string())?);
        }
        drop(stmt);

        let mut vus: HashMap<String, i64> = HashMap::new();
        let mut a_supprimer: Vec<i64> = Vec::new();
        let mut a_nettoyer: Vec<(i64, String)> = Vec::new();

        for (id, nom) in lignes {
            let propre = nom.trim().to_string();
            let normalise = Self::normaliser_utilisateur(&propre);
            if normalise.is_empty() {
                a_supprimer.push(id);
                continue;
            }
            if vus.contains_key(&normalise) {
                a_supprimer.push(id);
            } else {
                vus.insert(normalise, id);
                if propre != nom {
                    a_nettoyer.push((id, propre));
                }
            }
        }

        for (id, nouveau) in a_nettoyer {
            conn.execute(
                "UPDATE Utilisateur SET NomUtilisateur = ?1 WHERE Id = ?2",
                params![nouveau, id],
            )
            .map_err(|e| format!("Nettoyage du compte impossible : {}", e))?;
        }

        for id in a_supprimer {
            conn.execute("DELETE FROM Utilisateur WHERE Id = ?1", params![id])
                .map_err(|e| format!("Nettoyage d'un compte invalide impossible : {}", e))?;
        }

        Ok(())
    }

    pub fn aucun_utilisateur(&self) -> Result<bool, String> {
        let bases = self.lister_bases()?;
        for base in &bases {
            let chemin = self.dossier.join(format!("pointage_{}.db", base));
            let conn = Connection::open(&chemin)
                .map_err(|e| format!("Impossible de vérifier la base {} : {}", chemin.display(), e))?;
            let table_existe: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='Utilisateur'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if table_existe > 0 {
                let count: i64 = conn
                    .query_row("SELECT COUNT(*) FROM Utilisateur", [], |r| r.get(0))
                    .map_err(|e| format!("Lecture des comptes impossible : {}", e))?;
                if count > 0 {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    pub fn creer_utilisateur(
        &self,
        nom_utilisateur: &str,
        mot_de_passe: &str,
        nom_complet: &str,
    ) -> Result<Utilisateur, String> {
        let nom_utilisateur = nom_utilisateur.trim();
        if nom_utilisateur.is_empty() {
            return Err("Nom d'utilisateur obligatoire.".into());
        }
        if mot_de_passe.chars().count() < 8 {
            return Err("Le mot de passe doit contenir au moins 8 caractères.".into());
        }

        let nom_normalise = Self::normaliser_utilisateur(nom_utilisateur);
        if nom_normalise.is_empty() {
            return Err("Nom d'utilisateur invalide.".into());
        }

        let chemin = self.chemin_pour(nom_utilisateur);
        let conn = Connection::open(&chemin).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )
        .map_err(|e| e.to_string())?;
        Self::creer_tables(&conn)?;
        Self::migrer_tables(&conn)?;
        Self::migrer_utilisateurs(&conn)?;

        let existe = {
            let mut stmt = conn
                .prepare("SELECT NomUtilisateur FROM Utilisateur")
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            let mut trouve = false;
            for item in iter {
                let existant = item.map_err(|e| e.to_string())?;
                if Self::normaliser_utilisateur(&existant) == nom_normalise {
                    trouve = true;
                    break;
                }
            }
            trouve
        };

        if existe {
            return Err(format!(
                "Le compte '{}' existe déjà dans cette base.",
                nom_utilisateur
            ));
        }

        let sel = securite::generer_sel();
        let hash = securite::hacher_mot_de_passe(mot_de_passe, &sel);

        conn.execute(
            "INSERT INTO Utilisateur (NomUtilisateur, MotDePasseHash, Sel, NomComplet, Role)
             VALUES (?1, ?2, ?3, ?4, 'operateur')",
            params![nom_utilisateur, hash, sel, nom_complet],
        )
        .map_err(|e| e.to_string())?;

        let id = conn.last_insert_rowid();

        Ok(Utilisateur {
            id,
            nom_utilisateur: nom_utilisateur.to_string(),
            mot_de_passe_hash: hash,
            sel,
            nom_complet: nom_complet.to_string(),
            role: "operateur".into(),
            date_creation: None,
        })
    }

    pub fn authentifier_en_arriere_plan(
        &self,
        nom_utilisateur: String,
        mot_de_passe: String,
    ) -> Receiver<Result<Option<Utilisateur>, String>> {
        let chemin = self.chemin_pour(&nom_utilisateur);
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let resultat = Self::authentifier_sur_chemin(
                &chemin,
                &nom_utilisateur,
                &mot_de_passe,
            );
            let _ = tx.send(resultat);
        });
        rx
    }

    #[allow(dead_code)]
    pub fn authentifier(
        &self,
        nom_utilisateur: &str,
        mot_de_passe: &str,
    ) -> Result<Option<Utilisateur>, String> {
        let chemin = self.chemin_pour(nom_utilisateur);
        Self::authentifier_sur_chemin(&chemin, nom_utilisateur, mot_de_passe)
    }

    fn authentifier_sur_chemin(
        chemin: &Path,
        nom_utilisateur: &str,
        mot_de_passe: &str,
    ) -> Result<Option<Utilisateur>, String> {
        let nom_saisi = nom_utilisateur.trim();
        let nom_normalise = Self::normaliser_utilisateur(nom_saisi);
        if nom_normalise.is_empty() {
            return Ok(None);
        }
        if !chemin.exists() {
            return Ok(None);
        }

        let conn = Connection::open(chemin).map_err(|e| e.to_string())?;
        let table_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='Utilisateur'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if table_existe == 0 {
            return Ok(None);
        }

        Self::migrer_utilisateurs(&conn)?;

        let row = {
            let mut stmt = conn
                .prepare(
                    "SELECT Id, NomUtilisateur, MotDePasseHash, Sel, NomComplet, Role
                     FROM Utilisateur ORDER BY Id",
                )
                .map_err(|e| format!("Lecture du compte impossible : {}", e))?;
            let iter = stmt
                .query_map([], |r| {
                    Ok(Utilisateur {
                        id: r.get(0)?,
                        nom_utilisateur: r.get(1)?,
                        mot_de_passe_hash: r.get(2)?,
                        sel: r.get(3)?,
                        nom_complet: r.get(4)?,
                        role: r.get(5)?,
                        date_creation: None,
                    })
                })
                .map_err(|e| format!("Lecture du compte impossible : {}", e))?;
            let mut trouve = None;
            for item in iter {
                let u = item.map_err(|e| format!("Lecture du compte impossible : {}", e))?;
                if Self::normaliser_utilisateur(&u.nom_utilisateur) == nom_normalise {
                    trouve = Some(u);
                    break;
                }
            }
            trouve
        };

        if let Some(mut u) = row {
            if securite::verifier_mot_de_passe(mot_de_passe, &u.sel, &u.mot_de_passe_hash) {
                if u.nom_utilisateur == nom_normalise && nom_saisi != u.nom_utilisateur {
                    if conn
                        .execute(
                            "UPDATE Utilisateur SET NomUtilisateur = ?1 WHERE Id = ?2",
                            params![nom_saisi, u.id],
                        )
                        .is_ok()
                    {
                        u.nom_utilisateur = nom_saisi.to_string();
                    }
                }
                if securite::est_ancien_hash(&u.mot_de_passe_hash) {
                    let nouveau_sel = securite::generer_sel();
                    let nouveau_hash = securite::hacher_mot_de_passe(mot_de_passe, &nouveau_sel);
                    conn.execute(
                        "UPDATE Utilisateur SET MotDePasseHash = ?1, Sel = ?2 WHERE Id = ?3",
                        params![nouveau_hash, nouveau_sel, u.id],
                    )
                    .map_err(|e| format!("Mise à niveau de la sécurité du compte impossible : {}", e))?;
                    u.mot_de_passe_hash = nouveau_hash;
                    u.sel = nouveau_sel;
                }
                return Ok(Some(u));
            }
        }
        Ok(None)
    }

    pub fn changer_mot_de_passe(
        &self,
        utilisateur_id: i64,
        nouveau: &str,
    ) -> Result<(), String> {
        if nouveau.chars().count() < 8 {
            return Err("Le nouveau mot de passe doit contenir au moins 8 caractères.".into());
        }
        self.with_conn(|conn| {
            let nsel = securite::generer_sel();
            let nhash = securite::hacher_mot_de_passe(nouveau, &nsel);
            let lignes = conn
                .execute(
                    "UPDATE Utilisateur SET MotDePasseHash = ?1, Sel = ?2 WHERE Id = ?3",
                    params![nhash, nsel, utilisateur_id],
                )
                .map_err(|e| e.to_string())?;
            if lignes == 0 {
                return Err("Compte introuvable.".into());
            }
            Ok(())
        })
    }

    #[allow(dead_code)]
    pub fn mettre_a_jour_nom_complet(&self, id: i64, nom: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE Utilisateur SET NomComplet = ?1 WHERE Id = ?2",
                params![nom, id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn mettre_a_jour_profil(
        &self,
        id: i64,
        ancien_nom_utilisateur: &str,
        nouveau_nom_utilisateur: &str,
        nouveau_nom_complet: &str,
    ) -> Result<String, String> {
        let nom_complet = nouveau_nom_complet.trim();
        if nom_complet.is_empty() {
            return Err("Le nom complet est obligatoire.".into());
        }
        let nouveau_affiche = nouveau_nom_utilisateur.trim();
        let nouveau_norm = Self::normaliser_utilisateur(nouveau_affiche);
        if nouveau_norm.is_empty() {
            return Err("Le nom d'utilisateur est invalide.".into());
        }
        let ancien_norm = Self::normaliser_utilisateur(ancien_nom_utilisateur.trim());

        if nouveau_norm == ancien_norm {
            self.with_conn(|conn| {
                let lignes = conn
                    .execute(
                        "UPDATE Utilisateur SET NomComplet = ?1, NomUtilisateur = ?2 WHERE Id = ?3",
                        params![nom_complet, nouveau_affiche, id],
                    )
                    .map_err(|e| e.to_string())?;
                if lignes == 0 {
                    return Err("Compte introuvable.".into());
                }
                Ok(())
            })?;
            return Ok(nouveau_affiche.to_string());
        }

        let nouveau_chemin = self.chemin_pour(nouveau_affiche);
        if nouveau_chemin.exists() {
            return Err(format!(
                "Le nom d'utilisateur '{}' est déjà utilisé.",
                nouveau_affiche
            ));
        }

        let ancien_chemin = self
            .chemin_actif
            .borrow()
            .clone()
            .ok_or_else(|| "Aucune session ouverte".to_string())?;

        let suffixe = chrono::Local::now().format("%Y%m%d_%H%M%S_%f").to_string();
        let temp_chemin = self.dossier.join(format!(
            ".pointage_{}_{}_{}.tmp.db",
            nouveau_norm,
            std::process::id(),
            suffixe
        ));
        let temp_str = temp_chemin.to_string_lossy().replace('\'', "''");

        self.with_conn(|conn| {
            conn.execute_batch(&format!("VACUUM INTO '{}';", temp_str))
                .map_err(|e| format!("Création de la nouvelle base impossible : {}", e))?;
            Ok(())
        })?;

        let maj_copie = (|| -> Result<(), String> {
            let copie = Connection::open(&temp_chemin).map_err(|e| e.to_string())?;
            copie
                .execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = DELETE;")
                .map_err(|e| e.to_string())?;
            let lignes = copie
                .execute(
                    "UPDATE Utilisateur SET NomComplet = ?1, NomUtilisateur = ?2 WHERE Id = ?3",
                    params![nom_complet, nouveau_affiche, id],
                )
                .map_err(|e| e.to_string())?;
            if lignes == 0 {
                return Err("Compte introuvable.".into());
            }
            let integrite: String = copie
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if integrite.to_lowercase() != "ok" {
                return Err(format!("Vérification de la base échouée : {}", integrite));
            }
            Ok(())
        })();

        if let Err(e) = maj_copie {
            let _ = std::fs::remove_file(&temp_chemin);
            return Err(e);
        }

        if let Err(e) = std::fs::rename(&temp_chemin, &nouveau_chemin) {
            let _ = std::fs::remove_file(&temp_chemin);
            return Err(format!("Impossible de créer le nouveau fichier de compte : {}", e));
        }

        self.fermer_session();

        let mut erreur_suppression = None;
        for _ in 0..8 {
            if !ancien_chemin.exists() {
                erreur_suppression = None;
                break;
            }
            match std::fs::remove_file(&ancien_chemin) {
                Ok(()) => {
                    erreur_suppression = None;
                    break;
                }
                Err(e) => {
                    erreur_suppression = Some(e.to_string());
                    thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }

        if let Some(err) = erreur_suppression {
            let _ = std::fs::remove_file(&nouveau_chemin);
            let _ = self.ouvrir_session(&ancien_norm);
            return Err(format!(
                "Impossible de remplacer l'ancien fichier de compte : {}",
                err
            ));
        }

        let wal_ancien = PathBuf::from(format!("{}-wal", ancien_chemin.to_string_lossy()));
        let shm_ancien = PathBuf::from(format!("{}-shm", ancien_chemin.to_string_lossy()));
        let _ = std::fs::remove_file(wal_ancien);
        let _ = std::fs::remove_file(shm_ancien);

        self.ouvrir_session(nouveau_affiche)?;
        Ok(nouveau_affiche.to_string())
    }

    fn lire_parametre_heure(conn: &Connection, cle: &str, defaut: NaiveTime) -> NaiveTime {
        conn.query_row(
            "SELECT Valeur FROM Parametre WHERE Cle = ?1",
            params![cle],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .ok()
        .flatten()
        .flatten()
        .and_then(|s| {
            let s = s.trim();
            NaiveTime::parse_from_str(s, "%H:%M")
                .or_else(|_| NaiveTime::parse_from_str(s, "%H:%M:%S"))
                .ok()
        })
        .unwrap_or(defaut)
    }

    fn query_horaires_reference(conn: &Connection) -> HorairesReference {
        let def = HorairesReference::default();
        HorairesReference {
            matin_arrivee: Self::lire_parametre_heure(conn, "HoraireMatinArrivee", def.matin_arrivee),
            matin_sortie: Self::lire_parametre_heure(conn, "HoraireMatinSortie", def.matin_sortie),
            aprem_arrivee: Self::lire_parametre_heure(conn, "HoraireApremArrivee", def.aprem_arrivee),
            aprem_sortie: Self::lire_parametre_heure(conn, "HoraireApremSortie", def.aprem_sortie),
        }
    }

    pub fn get_horaires_reference(&self) -> HorairesReference {
        self.with_conn(|conn| Ok(Self::query_horaires_reference(conn)))
            .unwrap_or_default()
    }

    pub fn set_horaires_reference(&self, h: &HorairesReference) -> Result<(), String> {
        if h.matin_sortie <= h.matin_arrivee {
            return Err("La sortie du matin doit être postérieure à l'arrivée du matin.".into());
        }
        if h.aprem_sortie <= h.aprem_arrivee {
            return Err("La sortie de l'après-midi doit être postérieure à l'arrivée de l'après-midi.".into());
        }
        if h.aprem_arrivee < h.matin_sortie {
            return Err("L'arrivée de l'après-midi ne peut pas être antérieure à la sortie du matin.".into());
        }
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
            let paires = [
                ("HoraireMatinArrivee", h.matin_arrivee.format("%H:%M").to_string()),
                ("HoraireMatinSortie", h.matin_sortie.format("%H:%M").to_string()),
                ("HoraireApremArrivee", h.aprem_arrivee.format("%H:%M").to_string()),
                ("HoraireApremSortie", h.aprem_sortie.format("%H:%M").to_string()),
            ];
            for (cle, val) in paires {
                tx.execute(
                    "INSERT INTO Parametre (Cle, Valeur) VALUES (?1, ?2)
                     ON CONFLICT(Cle) DO UPDATE SET Valeur = excluded.Valeur",
                    params![cle, val],
                )
                .map_err(|e| e.to_string())?;
            }
            tx.commit().map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn get_parametre(&self, cle: &str) -> Result<Option<String>, String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT Valeur FROM Parametre WHERE Cle = ?1",
                params![cle],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map(|opt| opt.flatten())
            .map_err(|e| e.to_string())
        })
    }

    pub fn set_parametre(&self, cle: &str, valeur: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO Parametre (Cle, Valeur) VALUES (?1, ?2)
                 ON CONFLICT(Cle) DO UPDATE SET Valeur = excluded.Valeur",
                params![cle, valeur],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn get_personnel(&self) -> Result<Vec<Personnel>, String> {
        self.with_conn(|conn| Self::query_personnel(conn))
    }

    fn query_personnel(conn: &Connection) -> Result<Vec<Personnel>, String> {
        let mut stmt = conn
            .prepare(
                "SELECT Id, Nom, Prenom, Matricule, Telephone, Adresse, Email, Statut, Grade, SituationFamiliale, DateArrivee
                 FROM Personnel ORDER BY Nom, Prenom",
            )
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map([], |r| {
                let date_str: Option<String> = r.get(10)?;
                let date_arrivee = match date_str {
                    Some(s) => Some(convertir_date_sql(&s, 10)?),
                    None => None,
                };
                Ok(Personnel {
                    id: r.get(0)?,
                    nom: r.get(1)?,
                    prenom: r.get(2)?,
                    matricule: r.get(3)?,
                    telephone: r.get(4)?,
                    adresse: r.get(5)?,
                    email: r.get(6)?,
                    statut: r.get(7)?,
                    grade: r.get(8)?,
                    situation_familiale: r.get(9)?,
                    date_arrivee,
                })
            })
            .map_err(|e| e.to_string())?;
        iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn ajouter_personnel(&self, p: &Personnel) -> Result<i64, String> {
        self.with_conn(|conn| {
            let date_str = p.date_arrivee.map(|d| d.format("%Y-%m-%d").to_string());
            conn.execute(
                "INSERT INTO Personnel (Nom, Prenom, Matricule, Telephone, Adresse, Email, Statut, Grade, SituationFamiliale, DateArrivee)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    p.nom, p.prenom, p.matricule, p.telephone, p.adresse,
                    p.email, p.statut, p.grade, p.situation_familiale, date_str
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn modifier_personnel(&self, p: &Personnel) -> Result<(), String> {
        self.with_conn(|conn| {
            let date_str = p.date_arrivee.map(|d| d.format("%Y-%m-%d").to_string());
            conn.execute(
                "UPDATE Personnel SET Nom=?1, Prenom=?2, Matricule=?3, Telephone=?4, Adresse=?5,
                 Email=?6, Statut=?7, Grade=?8, SituationFamiliale=?9, DateArrivee=?10 WHERE Id=?11",
                params![
                    p.nom, p.prenom, p.matricule, p.telephone, p.adresse,
                    p.email, p.statut, p.grade, p.situation_familiale, date_str, p.id
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn supprimer_personnel(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            let historiques: i64 = conn.query_row(
                "SELECT (SELECT COUNT(*) FROM EnregistrementPointage WHERE PersonnelId=?1) + (SELECT COUNT(*) FROM Conge WHERE PersonnelId=?1)",
                params![id],
                |r| r.get(0),
            ).map_err(|e| e.to_string())?;
            if historiques > 0 {
                return Err("Suppression refusée : cet employé possède des pointages ou des congés historiques. Modifiez plutôt son statut pour le conserver dans les bilans.".into());
            }
            let lignes = conn.execute("DELETE FROM Personnel WHERE Id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            if lignes == 0 {
                return Err("Employé introuvable.".into());
            }
            Ok(())
        })
    }

    fn lire_pointage(r: &rusqlite::Row) -> rusqlite::Result<EnregistrementPointage> {
        let date_str: String = r.get(2)?;
        let date = convertir_date_sql(&date_str, 2)?;

        Ok(EnregistrementPointage {
            id: r.get(0)?,
            personnel_id: r.get(1)?,
            date_pointage: date,
            matin_arrivee: convertir_heure_sql(r.get(3)?, 3)?,
            matin_sortie: convertir_heure_sql(r.get(4)?, 4)?,
            apres_midi_arrivee: convertir_heure_sql(r.get(5)?, 5)?,
            apres_midi_sortie: convertir_heure_sql(r.get(6)?, 6)?,
            observation: r.get(7)?,
            nom_complet: r.get(8)?,
        })
    }

    const SELECT_POINTAGE: &'static str =
        "SELECT ep.Id, ep.PersonnelId, ep.DatePointage,
                ep.MatinArrivee, ep.MatinSortie,
                ep.ApresMidiArrivee, ep.ApresMidiSortie,
                ep.Observation, (p.Nom || ' ' || p.Prenom) AS NomComplet
         FROM EnregistrementPointage ep
         INNER JOIN Personnel p ON p.Id = ep.PersonnelId ";

    pub fn get_pointages_du_jour(
        &self,
        date: NaiveDate,
    ) -> Result<Vec<EnregistrementPointage>, String> {
        self.with_conn(|conn| {
            let sql = format!(
                "{} WHERE ep.DatePointage = ?1 ORDER BY p.Nom, p.Prenom",
                Self::SELECT_POINTAGE
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(
                    params![date.format("%Y-%m-%d").to_string()],
                    Self::lire_pointage,
                )
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        })
    }

    pub fn get_pointages_periode(
        &self,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<EnregistrementPointage>, String> {
        self.with_conn(|conn| Self::query_pointages_periode(conn, debut, fin))
    }

    pub fn get_pointages_periode_personnel(
        &self,
        personnel_id: i64,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<EnregistrementPointage>, String> {
        self.with_conn(|conn| {
            let sql = format!(
                "{} WHERE ep.PersonnelId = ?1 AND ep.DatePointage BETWEEN ?2 AND ?3 ORDER BY ep.DatePointage DESC",
                Self::SELECT_POINTAGE
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(
                    params![
                        personnel_id,
                        debut.format("%Y-%m-%d").to_string(),
                        fin.format("%Y-%m-%d").to_string()
                    ],
                    Self::lire_pointage,
                )
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        })
    }

    fn query_pointages_periode(
        conn: &Connection,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<EnregistrementPointage>, String> {
        let sql = format!(
            "{} WHERE ep.DatePointage BETWEEN ?1 AND ?2 ORDER BY ep.DatePointage DESC, p.Nom, p.Prenom",
            Self::SELECT_POINTAGE
        );
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map(
                params![
                    debut.format("%Y-%m-%d").to_string(),
                    fin.format("%Y-%m-%d").to_string()
                ],
                Self::lire_pointage,
            )
            .map_err(|e| e.to_string())?;
        iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn enregistrer_pointage(
        &self,
        personnel_id: i64,
        date: NaiveDate,
        matin_arrivee: Option<NaiveTime>,
        matin_sortie: Option<NaiveTime>,
        aprem_arrivee: Option<NaiveTime>,
        aprem_sortie: Option<NaiveTime>,
        observation: Option<String>,
    ) -> Result<(), String> {
        if let (Some(arrivee), Some(sortie)) = (matin_arrivee, matin_sortie) {
            if sortie < arrivee {
                return Err("La sortie du matin doit être postérieure ou égale à l'arrivée.".into());
            }
        }
        if let (Some(arrivee), Some(sortie)) = (aprem_arrivee, aprem_sortie) {
            if sortie < arrivee {
                return Err("La sortie de l'après-midi doit être postérieure ou égale à l'arrivée.".into());
            }
        }
        self.with_conn(|conn| {
            let fmt = |t: Option<NaiveTime>| t.map(|x| x.format("%H:%M:%S").to_string());
            conn.execute(
                "INSERT INTO EnregistrementPointage
                 (PersonnelId, DatePointage, MatinArrivee, MatinSortie, ApresMidiArrivee, ApresMidiSortie, Observation)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(PersonnelId, DatePointage) DO UPDATE SET
                    MatinArrivee = excluded.MatinArrivee,
                    MatinSortie = excluded.MatinSortie,
                    ApresMidiArrivee = excluded.ApresMidiArrivee,
                    ApresMidiSortie = excluded.ApresMidiSortie,
                    Observation = excluded.Observation",
                params![
                    personnel_id,
                    date.format("%Y-%m-%d").to_string(),
                    fmt(matin_arrivee),
                    fmt(matin_sortie),
                    fmt(aprem_arrivee),
                    fmt(aprem_sortie),
                    observation
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn supprimer_pointage(&self, personnel_id: i64, date: NaiveDate) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM EnregistrementPointage WHERE PersonnelId = ?1 AND DatePointage = ?2",
                params![personnel_id, date.format("%Y-%m-%d").to_string()],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn get_statistiques_mois(
        &self,
        annee: i32,
        mois: u32,
    ) -> Result<HashMap<u32, i64>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT CAST(strftime('%d', ep.DatePointage) AS INTEGER) AS Jour, COUNT(*)
                     FROM EnregistrementPointage ep
                     INNER JOIN Personnel p ON p.Id = ep.PersonnelId
                     WHERE strftime('%Y', ep.DatePointage) = ?1 AND strftime('%m', ep.DatePointage) = ?2
                       AND (p.DateArrivee IS NULL OR ep.DatePointage >= p.DateArrivee)
                       AND (ep.MatinArrivee IS NOT NULL OR ep.MatinSortie IS NOT NULL
                            OR ep.ApresMidiArrivee IS NOT NULL OR ep.ApresMidiSortie IS NOT NULL)
                     GROUP BY Jour",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(
                    params![format!("{:04}", annee), format!("{:02}", mois)],
                    |r| Ok((r.get::<_, u32>(0)?, r.get::<_, i64>(1)?)),
                )
                .map_err(|e| e.to_string())?;
            let mut map = HashMap::new();
            for item in iter {
                let (j, n) = item.map_err(|e| e.to_string())?;
                map.insert(j, n);
            }
            Ok(map)
        })
    }

    pub fn get_jours_pointes_du_mois(
        &self,
        personnel_id: i64,
        annee: i32,
        mois: u32,
    ) -> Result<HashSet<u32>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT DISTINCT CAST(strftime('%d', ep.DatePointage) AS INTEGER)
                     FROM EnregistrementPointage ep
                     INNER JOIN Personnel p ON p.Id = ep.PersonnelId
                     WHERE ep.PersonnelId = ?1
                       AND strftime('%Y', ep.DatePointage) = ?2
                       AND strftime('%m', ep.DatePointage) = ?3
                       AND (p.DateArrivee IS NULL OR ep.DatePointage >= p.DateArrivee)
                       AND (ep.MatinArrivee IS NOT NULL OR ep.MatinSortie IS NOT NULL
                            OR ep.ApresMidiArrivee IS NOT NULL OR ep.ApresMidiSortie IS NOT NULL)",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(
                    params![
                        personnel_id,
                        format!("{:04}", annee),
                        format!("{:02}", mois)
                    ],
                    |r| r.get::<_, u32>(0),
                )
                .map_err(|e| e.to_string())?;
            let mut set = HashSet::new();
            for item in iter {
                set.insert(item.map_err(|e| e.to_string())?);
            }
            Ok(set)
        })
    }

    pub fn get_jours_feries_du_mois(
        &self,
        annee: i32,
        mois: u32,
    ) -> Result<HashMap<u32, Vec<String>>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT CAST(strftime('%d', DatePointage) AS INTEGER) AS Jour, Periode
                     FROM JourFerie
                     WHERE strftime('%Y', DatePointage) = ?1
                       AND strftime('%m', DatePointage) = ?2
                     ORDER BY Jour",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(
                    params![format!("{:04}", annee), format!("{:02}", mois)],
                    |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)),
                )
                .map_err(|e| e.to_string())?;
            let mut map: HashMap<u32, Vec<String>> = HashMap::new();
            for item in iter {
                let (j, p) = item.map_err(|e| e.to_string())?;
                map.entry(j).or_default().push(p);
            }
            Ok(map)
        })
    }

    pub fn get_ferie_jour(&self, date: NaiveDate) -> Result<Option<String>, String> {
        self.with_conn(|conn| {
            let date_str = date.format("%Y-%m-%d").to_string();
            let mut stmt = conn
                .prepare("SELECT Periode FROM JourFerie WHERE DatePointage = ?1")
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(params![date_str], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            let mut periodes = Vec::new();
            for p in iter {
                periodes.push(p.map_err(|e| e.to_string())?);
            }
            if periodes.is_empty() {
                Ok(None)
            } else if periodes.iter().any(|p| p == "jour")
                || (periodes.iter().any(|p| p == "matin")
                    && periodes.iter().any(|p| p == "aprem"))
            {
                Ok(Some("jour".into()))
            } else {
                Ok(Some(periodes[0].clone()))
            }
        })
    }

    #[allow(dead_code)]
    pub fn set_ferie(
        &self,
        date: NaiveDate,
        periode: &str,
        actif: bool,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            let date_str = date.format("%Y-%m-%d").to_string();
            if actif {
                conn.execute(
                    "INSERT OR IGNORE INTO JourFerie (DatePointage, Periode) VALUES (?1, ?2)",
                    params![date_str, periode],
                )
                .map_err(|e| e.to_string())?;
            } else {
                conn.execute(
                    "DELETE FROM JourFerie WHERE DatePointage = ?1 AND Periode = ?2",
                    params![date_str, periode],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }

    #[allow(dead_code)]
    pub fn clear_ferie_jour(&self, date: NaiveDate) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM JourFerie WHERE DatePointage = ?1",
                params![date.format("%Y-%m-%d").to_string()],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn transition_ferie(
        &self,
        date: NaiveDate,
        courante: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
            let date_str = date.format("%Y-%m-%d").to_string();

            let suivante = match courante {
                None => {
                    tx.execute(
                        "INSERT OR IGNORE INTO JourFerie (DatePointage, Periode) VALUES (?1, 'jour')",
                        params![date_str],
                    )
                    .map_err(|e| e.to_string())?;
                    Some("jour")
                }
                Some("jour") => {
                    tx.execute(
                        "DELETE FROM JourFerie WHERE DatePointage = ?1",
                        params![date_str],
                    )
                    .map_err(|e| e.to_string())?;
                    tx.execute(
                        "INSERT INTO JourFerie (DatePointage, Periode) VALUES (?1, 'matin')",
                        params![date_str],
                    )
                    .map_err(|e| e.to_string())?;
                    Some("matin")
                }
                Some("matin") => {
                    tx.execute(
                        "DELETE FROM JourFerie WHERE DatePointage = ?1",
                        params![date_str],
                    )
                    .map_err(|e| e.to_string())?;
                    tx.execute(
                        "INSERT INTO JourFerie (DatePointage, Periode) VALUES (?1, 'aprem')",
                        params![date_str],
                    )
                    .map_err(|e| e.to_string())?;
                    Some("aprem")
                }
                Some("aprem") => {
                    tx.execute(
                        "DELETE FROM JourFerie WHERE DatePointage = ?1",
                        params![date_str],
                    )
                    .map_err(|e| e.to_string())?;
                    None
                }
                Some(_) => return Err("État de jour férié invalide.".into()),
            };

            tx.commit().map_err(|e| e.to_string())?;
            Ok(suivante.map(|s| s.to_string()))
        })
    }

    pub fn get_conges_personnel(&self, personnel_id: i64) -> Result<Vec<Conge>, String> {
        self.with_conn(|conn| Self::query_conges_personnel(conn, personnel_id))
    }

    fn query_conges_personnel(
        conn: &Connection,
        personnel_id: i64,
    ) -> Result<Vec<Conge>, String> {
        let mut stmt = conn
            .prepare(
                "SELECT Id, PersonnelId, DateDebut, DateFin, Periode
                 FROM Conge WHERE PersonnelId = ?1 ORDER BY DateDebut",
            )
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map(params![personnel_id], |r| {
                let dd: String = r.get(2)?;
                let df: String = r.get(3)?;
                Ok(Conge {
                    id: r.get(0)?,
                    personnel_id: r.get(1)?,
                    date_debut: convertir_date_sql(&dd, 2)?,
                    date_fin: convertir_date_sql(&df, 3)?,
                    periode: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_conges_du_mois(
        &self,
        annee: i32,
        mois: u32,
    ) -> Result<Vec<Conge>, String> {
        self.with_conn(|conn| {
            let debut_mois = NaiveDate::from_ymd_opt(annee, mois, 1)
                .ok_or_else(|| "Année ou mois invalide.".to_string())?;
            let nb = jours_dans_mois(annee, mois);
            let fin_mois = NaiveDate::from_ymd_opt(annee, mois, nb)
                .ok_or_else(|| "Année ou mois invalide.".to_string())?;
            let mut stmt = conn
                .prepare(
                    "SELECT Id, PersonnelId, DateDebut, DateFin, Periode
                     FROM Conge
                     WHERE DateFin >= ?1 AND DateDebut <= ?2
                     ORDER BY PersonnelId, DateDebut",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(
                    params![
                        debut_mois.format("%Y-%m-%d").to_string(),
                        fin_mois.format("%Y-%m-%d").to_string()
                    ],
                    |r| {
                        let dd: String = r.get(2)?;
                        let df: String = r.get(3)?;
                        Ok(Conge {
                            id: r.get(0)?,
                            personnel_id: r.get(1)?,
                            date_debut: convertir_date_sql(&dd, 2)?,
                            date_fin: convertir_date_sql(&df, 3)?,
                            periode: r.get(4)?,
                        })
                    },
                )
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        })
    }

    pub fn get_conges_du_jour(
        &self,
        date: NaiveDate,
    ) -> Result<HashMap<i64, Vec<String>>, String> {
        self.with_conn(|conn| {
            let date_str = date.format("%Y-%m-%d").to_string();
            let mut stmt = conn
                .prepare(
                    "SELECT PersonnelId, Periode FROM Conge
                     WHERE DateDebut <= ?1 AND DateFin >= ?1",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(params![date_str], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(|e| e.to_string())?;
            let mut map: HashMap<i64, Vec<String>> = HashMap::new();
            for item in iter {
                let (pid, per) = item.map_err(|e| e.to_string())?;
                map.entry(pid).or_default().push(per);
            }
            Ok(map)
        })
    }

    #[allow(dead_code)]
    pub fn conges_du_jour_pour(
        &self,
        personnel_id: i64,
        date: NaiveDate,
    ) -> Result<Vec<String>, String> {
        self.with_conn(|conn| {
            let date_str = date.format("%Y-%m-%d").to_string();
            let mut stmt = conn
                .prepare(
                    "SELECT Periode FROM Conge
                     WHERE PersonnelId = ?1 AND DateDebut <= ?2 AND DateFin >= ?2",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map(params![personnel_id, date_str], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for p in iter {
                out.push(p.map_err(|e| e.to_string())?);
            }
            Ok(out)
        })
    }

    pub fn ajouter_conge(
        &self,
        personnel_id: i64,
        debut: NaiveDate,
        fin: NaiveDate,
        periode: &str,
    ) -> Result<i64, String> {
        if fin < debut {
            return Err("La date de fin doit etre posterieure ou egale a la date de debut.".into());
        }
        if !matches!(periode, "jour" | "matin" | "aprem") {
            return Err("Periode invalide.".into());
        }
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
            let debut_str = debut.format("%Y-%m-%d").to_string();
            let fin_str = fin.format("%Y-%m-%d").to_string();
            let chevauchement: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM Conge
                     WHERE PersonnelId = ?1
                       AND DateDebut <= ?2
                       AND DateFin >= ?3
                       AND (Periode = 'jour' OR ?4 = 'jour' OR Periode = ?4)",
                    params![personnel_id, fin_str, debut_str, periode],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if chevauchement > 0 {
                return Err(
                    "Ce congé chevauche déjà un congé de même période ou un congé de journée entière."
                        .into(),
                );
            }
            tx.execute(
                "INSERT INTO Conge (PersonnelId, DateDebut, DateFin, Periode) VALUES (?1, ?2, ?3, ?4)",
                params![personnel_id, debut_str, fin_str, periode],
            )
            .map_err(|e| e.to_string())?;
            let id = tx.last_insert_rowid();
            tx.commit().map_err(|e| e.to_string())?;
            Ok(id)
        })
    }

    pub fn supprimer_conge(&self, conge_id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            let lignes = conn
                .execute("DELETE FROM Conge WHERE Id = ?1", params![conge_id])
                .map_err(|e| e.to_string())?;
            if lignes == 0 {
                return Err("Congé introuvable.".into());
            }
            Ok(())
        })
    }

    fn query_bilan(
        conn: &Connection,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<BilanPersonnel>, String> {
        let mut stmt = conn
            .prepare(
                "SELECT p.Nom, p.Prenom,
                        SUM(CASE WHEN ep.MatinArrivee IS NOT NULL OR ep.MatinSortie IS NOT NULL
                                      OR ep.ApresMidiArrivee IS NOT NULL OR ep.ApresMidiSortie IS NOT NULL
                                 THEN 1 ELSE 0 END) AS JoursPresents,
                        SUM(CASE WHEN ep.MatinArrivee IS NOT NULL OR ep.MatinSortie IS NOT NULL THEN 1 ELSE 0 END),
                        SUM(CASE WHEN ep.ApresMidiArrivee IS NOT NULL OR ep.ApresMidiSortie IS NOT NULL THEN 1 ELSE 0 END),
                        SUM(
                          CASE WHEN ep.MatinArrivee IS NOT NULL AND ep.MatinSortie IS NOT NULL
                                    AND ep.MatinSortie >= ep.MatinArrivee
                               THEN COALESCE(strftime('%s', ep.MatinSortie) - strftime('%s', ep.MatinArrivee), 0)
                               ELSE 0 END
                          + CASE WHEN ep.ApresMidiArrivee IS NOT NULL AND ep.ApresMidiSortie IS NOT NULL
                                      AND ep.ApresMidiSortie >= ep.ApresMidiArrivee
                                 THEN COALESCE(strftime('%s', ep.ApresMidiSortie) - strftime('%s', ep.ApresMidiArrivee), 0)
                                 ELSE 0 END
                        ),
                        AVG(CASE WHEN ep.MatinArrivee IS NOT NULL THEN strftime('%s', ep.MatinArrivee) END)
                 FROM Personnel p
                 LEFT JOIN EnregistrementPointage ep
                     ON ep.PersonnelId = p.Id AND ep.DatePointage BETWEEN ?1 AND ?2
                     AND (p.DateArrivee IS NULL OR ep.DatePointage >= p.DateArrivee)
                 GROUP BY p.Id, p.Nom, p.Prenom
                 ORDER BY p.Nom, p.Prenom",
            )
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map(
                params![
                    debut.format("%Y-%m-%d").to_string(),
                    fin.format("%Y-%m-%d").to_string()
                ],
                |r| {
                    let sec_total: Option<f64> = r.get(5)?;
                    let moy: Option<f64> = r.get(6)?;
                    let total_heures = sec_total.map(|s| s / 3600.0).unwrap_or(0.0);
                    let moyenne_arrivee = moy
                        .map(|s| {
                            let t = s.round() as i64 % 86400;
                            format!("{:02}:{:02}", t / 3600, (t % 3600) / 60)
                        })
                        .unwrap_or_else(|| "-".into());
                    Ok(BilanPersonnel {
                        nom: format!("{} {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?)
                            .trim()
                            .to_string(),
                        jours_presents: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                        matins_presents: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                        apres_midis_presents: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                        total_heures,
                        moyenne_arrivee,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    fn charger_feries_par_date(
        conn: &Connection,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<HashMap<NaiveDate, Vec<String>>, String> {
        let mut map: HashMap<NaiveDate, Vec<String>> = HashMap::new();
        let mut stmt = conn
            .prepare(
                "SELECT DatePointage, Periode
                 FROM JourFerie
                 WHERE DatePointage BETWEEN ?1 AND ?2",
            )
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map(
                params![
                    debut.format("%Y-%m-%d").to_string(),
                    fin.format("%Y-%m-%d").to_string()
                ],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .map_err(|e| e.to_string())?;
        for item in iter {
            let (d, p) = item.map_err(|e| e.to_string())?;
            let date = convertir_date_sql(&d, 0).map_err(|e| e.to_string())?;
            map.entry(date).or_default().push(p);
        }
        Ok(map)
    }

    fn charger_conges_par_date(
        conn: &Connection,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<HashMap<i64, Vec<(NaiveDate, NaiveDate, String)>>, String> {
        let mut map: HashMap<i64, Vec<(NaiveDate, NaiveDate, String)>> = HashMap::new();
        let mut stmt = conn
            .prepare(
                "SELECT PersonnelId, DateDebut, DateFin, Periode
                 FROM Conge
                 WHERE DateFin >= ?1 AND DateDebut <= ?2",
            )
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map(
                params![
                    debut.format("%Y-%m-%d").to_string(),
                    fin.format("%Y-%m-%d").to_string()
                ],
                |r| {
                    let dd: String = r.get(1)?;
                    let df: String = r.get(2)?;
                    Ok((
                        r.get::<_, i64>(0)?,
                        convertir_date_sql(&dd, 1)?,
                        convertir_date_sql(&df, 2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .map_err(|e| e.to_string())?;
        for item in iter {
            let (pid, dd, df, per) = item.map_err(|e| e.to_string())?;
            map.entry(pid).or_default().push((dd, df, per));
        }
        Ok(map)
    }

    fn ferie_entier(feries: &HashMap<NaiveDate, Vec<String>>, date: NaiveDate) -> bool {
        feries
            .get(&date)
            .map(|v| {
                v.iter().any(|p| p == "jour")
                    || (v.iter().any(|p| p == "matin") && v.iter().any(|p| p == "aprem"))
            })
            .unwrap_or(false)
    }

    fn periode_conges(
        conges: &HashMap<i64, Vec<(NaiveDate, NaiveDate, String)>>,
        personnel_id: i64,
        date: NaiveDate,
    ) -> (bool, bool) {
        let mut jour_entier = false;
        let mut matin = false;
        let mut aprem = false;
        if let Some(plages) = conges.get(&personnel_id) {
            for (d, f, p) in plages {
                if date >= *d && date <= *f {
                    match p.as_str() {
                        "jour" => jour_entier = true,
                        "matin" => matin = true,
                        "aprem" => aprem = true,
                        _ => {}
                    }
                }
            }
        }
        if jour_entier {
            (true, true)
        } else {
            (matin, aprem)
        }
    }

    #[allow(dead_code)]
    pub fn get_classement_periode(
        &self,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<(String, f64, usize)>, String> {
        self.with_conn(|conn| Self::query_classement_periode(conn, debut, fin))
    }

    fn query_classement_periode(
        conn: &Connection,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<(String, f64, usize)>, String> {
        if debut > fin {
            return Err("La date de début doit être antérieure ou égale à la date de fin.".into());
        }

        let personnel = Self::query_personnel(conn)?;
        let pointages = Self::query_pointages_periode(conn, debut, fin)?;
        let feries = Self::charger_feries_par_date(conn, debut, fin)?;
        let conges = Self::charger_conges_par_date(conn, debut, fin)?;
        let horaires = Self::query_horaires_reference(conn);

        let mut resultats = Vec::with_capacity(personnel.len());

        for p in personnel {
            let mut jours_ouvrables = 0u32;
            let mut date = debut;
            while date <= fin {
                let weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
                let avant_arrivee = p.date_arrivee.map(|d| date < d).unwrap_or(false);
                let (conge_matin, conge_aprem) = Self::periode_conges(&conges, p.id, date);
                if !weekend
                    && !avant_arrivee
                    && !Self::ferie_entier(&feries, date)
                    && !(conge_matin && conge_aprem)
                {
                    jours_ouvrables += 1;
                }
                date = match date.succ_opt() {
                    Some(d) => d,
                    None => break,
                };
            }

            let mut somme = 0.0_f64;
            let mut jours_evalues = 0_usize;

            for pt in pointages.iter().filter(|pt| pt.personnel_id == p.id) {
                let date = pt.date_pointage;
                if matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
                    || p.date_arrivee.map(|d| date < d).unwrap_or(false)
                    || Self::ferie_entier(&feries, date)
                {
                    continue;
                }

                let (conge_matin, conge_aprem) = Self::periode_conges(&conges, p.id, date);
                if conge_matin && conge_aprem {
                    continue;
                }

                let matin_bloque = conge_matin
                    || feries
                        .get(&date)
                        .map(|v| v.iter().any(|periode| periode == "matin"))
                        .unwrap_or(false);
                let aprem_bloque = conge_aprem
                    || feries
                        .get(&date)
                        .map(|v| v.iter().any(|periode| periode == "aprem"))
                        .unwrap_or(false);

                let mut points = 0.0;
                let mut points_max = 0.0;
                let mut a_pointe_periode_valide = false;

                if !matin_bloque {
                    points_max += 10.0;
                    if pt.matin_arrivee.is_some() || pt.matin_sortie.is_some() {
                        a_pointe_periode_valide = true;
                        if let Some(t) = pt.matin_arrivee {
                            points += horaires.note_matin_arrivee_5(t);
                        }
                        if let Some(t) = pt.matin_sortie {
                            points += horaires.note_matin_sortie_5(t);
                        }
                    }
                }

                if !aprem_bloque {
                    points_max += 10.0;
                    if pt.apres_midi_arrivee.is_some() || pt.apres_midi_sortie.is_some() {
                        a_pointe_periode_valide = true;
                        if let Some(t) = pt.apres_midi_arrivee {
                            points += horaires.note_aprem_arrivee_5(t);
                        }
                        if let Some(t) = pt.apres_midi_sortie {
                            points += horaires.note_aprem_sortie_5(t);
                        }
                    }
                }

                if points_max > 0.0 && a_pointe_periode_valide {
                    somme += (points / points_max) * 20.0;
                    jours_evalues += 1;
                }
            }

            let note = somme / f64::from(jours_ouvrables.max(1));
            resultats.push((p.nom_complet(), note, jours_evalues));
        }

        resultats.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.2.cmp(&a.2))
                .then(a.0.cmp(&b.0))
        });

        Ok(resultats)
    }

    pub fn exporter_snapshot(
        &self,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<ExportSnapshot, String> {
        if debut > fin {
            return Err("La date de début doit être antérieure ou égale à la date de fin.".into());
        }
        self.with_conn(|conn| {
            conn.execute_batch("BEGIN").map_err(|e| e.to_string())?;
            let resultat = (|| -> Result<ExportSnapshot, String> {
                let personnel = Self::query_personnel(conn)?;
                let pointages = Self::query_pointages_periode(conn, debut, fin)?;
                let bilan = Self::query_bilan(conn, debut, fin)?;
                let classement = Self::query_classement_periode(conn, debut, fin)?;
                let feries = {
                    let mut map: HashMap<String, Vec<String>> = HashMap::new();
                    let mut stmt = conn
                        .prepare(
                            "SELECT DatePointage, Periode FROM JourFerie
                             WHERE DatePointage BETWEEN ?1 AND ?2
                             ORDER BY DatePointage, Periode",
                        )
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map(
                            params![
                                debut.format("%Y-%m-%d").to_string(),
                                fin.format("%Y-%m-%d").to_string()
                            ],
                            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                        )
                        .map_err(|e| e.to_string())?;
                    for item in iter {
                        let (d, p) = item.map_err(|e| e.to_string())?;
                        map.entry(d).or_default().push(p);
                    }
                    map
                };
                let conges = {
                    let mut out = Vec::new();
                    let mut stmt = conn
                        .prepare(
                            "SELECT Id, PersonnelId, DateDebut, DateFin, Periode FROM Conge
                             WHERE DateFin >= ?1 AND DateDebut <= ?2
                             ORDER BY PersonnelId, DateDebut",
                        )
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map(
                            params![
                                debut.format("%Y-%m-%d").to_string(),
                                fin.format("%Y-%m-%d").to_string()
                            ],
                            |r| {
                                let dd: String = r.get(2)?;
                                let df: String = r.get(3)?;
                                Ok(Conge {
                                    id: r.get(0)?,
                                    personnel_id: r.get(1)?,
                                    date_debut: convertir_date_sql(&dd, 2)?,
                                    date_fin: convertir_date_sql(&df, 3)?,
                                    periode: r.get(4)?,
                                })
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    for item in iter {
                        out.push(item.map_err(|e| e.to_string())?);
                    }
                    out
                };
                let nom_entreprise = conn
                    .query_row(
                        "SELECT Valeur FROM Parametre WHERE Cle='NomEntreprise'",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?
                    .unwrap_or_else(|| "Pointage".into());
                Ok(ExportSnapshot {
                    personnel,
                    pointages,
                    bilan,
                    classement,
                    feries,
                    conges,
                    nom_entreprise,
                })
            })();
            match resultat {
                Ok(snap) => {
                    conn.execute_batch("COMMIT").map_err(|e| e.to_string())?;
                    Ok(snap)
                }
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    Err(e)
                }
            }
        })
    }

    pub fn exporter_base(&self, destination: &str) -> Result<(), String> {
        let dest_path = PathBuf::from(destination);
        if let Some(parent) = dest_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        if let (Some(actif), Ok(dest_canon)) = (
            self.chemin_actif.borrow().clone(),
            std::fs::canonicalize(&dest_path),
        ) {
            if let Ok(actif_canon) = std::fs::canonicalize(actif) {
                if actif_canon == dest_canon {
                    return Err("Choisissez un autre fichier : l'export ne peut pas écraser la base actuellement ouverte.".into());
                }
            }
        }
        let suffixe = chrono::Local::now().format("%Y%m%d_%H%M%S_%f").to_string();
        let nom = dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("pointage.db")
            .to_string();
        let mut temp_path = dest_path.clone();
        temp_path.set_file_name(format!(".{}.{}.{}.tmp.db", nom, std::process::id(), suffixe));
        let temp_str = temp_path.to_string_lossy().replace('\'', "''");
        self.with_conn(|conn| {
            conn.execute_batch(&format!("VACUUM INTO '{}';", temp_str))
                .map_err(|e| format!("Création de la copie impossible : {}", e))?;
            Ok(())
        })?;
        let nettoyage = (|| -> Result<(), String> {
            let copie = Connection::open(&temp_path).map_err(|e| e.to_string())?;
            copie
                .execute_batch("PRAGMA journal_mode=DELETE; PRAGMA secure_delete=ON;")
                .map_err(|e| {
                    format!(
                        "Préparation du nettoyage de la sauvegarde impossible : {}",
                        e
                    )
                })?;
            copie
                .execute_batch("DROP TABLE IF EXISTS Utilisateur;")
                .map_err(|e| format!("Impossible d'exclure les comptes de la sauvegarde : {}", e))?;
            copie
                .execute("DELETE FROM sqlite_sequence WHERE name = 'Utilisateur'", [])
                .map_err(|e| e.to_string())?;
            copie
                .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(|e| {
                    format!(
                        "Nettoyage physique des données de compte impossible : {}",
                        e
                    )
                })?;
            let integrite: String = copie
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if integrite.to_lowercase() != "ok" {
                return Err(format!(
                    "La vérification d'intégrité de la sauvegarde a échoué : {}",
                    integrite
                ));
            }
            Ok(())
        })();
        if let Err(e) = nettoyage {
            let _ = std::fs::remove_file(&temp_path);
            return Err(e);
        }
        let ancien = if dest_path.exists() {
            let mut backup = dest_path.clone();
            backup.set_file_name(format!("{}.{}.previous", nom, suffixe));
            std::fs::rename(&dest_path, &backup)
                .map_err(|e| format!("Impossible de protéger l'ancien export : {}", e))?;
            Some(backup)
        } else {
            None
        };
        if let Err(e) = std::fs::rename(&temp_path, &dest_path) {
            if let Some(ref backup) = ancien {
                let _ = std::fs::rename(backup, &dest_path);
            }
            let _ = std::fs::remove_file(&temp_path);
            return Err(format!("Impossible de finaliser l'export : {}", e));
        }
        if let Some(backup) = ancien {
            let _ = std::fs::remove_file(backup);
        }
        Ok(())
    }

    fn sauvegarde_avant_import(&self) -> Result<PathBuf, String> {
        let actif = self
            .chemin_actif
            .borrow()
            .clone()
            .ok_or("Aucune base active a sauvegarder.".to_string())?;

        let dossier_backups = self.dossier.join("backups");
        std::fs::create_dir_all(&dossier_backups).map_err(|e| e.to_string())?;

        let nom_fichier = actif
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("base")
            .to_string();

        let horodatage = chrono::Local::now().format("%Y%m%d_%H%M%S_%f").to_string();
        let nom_backup = format!("{}_{}_{}.db", nom_fichier, horodatage, std::process::id());
        let chemin_backup = dossier_backups.join(nom_backup);

        let dest_str = chemin_backup.to_string_lossy().to_string();
        let esc = dest_str.replace('\'', "''");
        self.with_conn(|conn| {
            conn.execute_batch(&format!("VACUUM INTO '{}';", esc))
                .map_err(|e| e.to_string())?;
            Ok(())
        })?;
        let nettoyage = (|| -> Result<(), String> {
            let copie = Connection::open(&chemin_backup).map_err(|e| e.to_string())?;
            copie
                .execute_batch("PRAGMA journal_mode=DELETE; PRAGMA secure_delete=ON;")
                .map_err(|e| {
                    format!(
                        "Préparation du nettoyage de la sauvegarde locale impossible : {}",
                        e
                    )
                })?;
            copie
                .execute_batch("DROP TABLE IF EXISTS Utilisateur;")
                .map_err(|e| {
                    format!(
                        "Impossible d'exclure les comptes de la sauvegarde locale : {}",
                        e
                    )
                })?;
            copie
                .execute("DELETE FROM sqlite_sequence WHERE name = 'Utilisateur'", [])
                .map_err(|e| e.to_string())?;
            copie
                .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(|e| format!("Nettoyage physique de la sauvegarde impossible : {}", e))?;
            let integrite: String = copie
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if integrite.to_lowercase() != "ok" {
                return Err(format!("Sauvegarde locale invalide : {}", integrite));
            }
            Ok(())
        })();
        if let Err(e) = nettoyage {
            let _ = std::fs::remove_file(&chemin_backup);
            return Err(e);
        }

        Ok(chemin_backup)
    }

    pub fn importer_base(&self, source: &str) -> Result<(), String> {
        let source_path = PathBuf::from(source);
        if !source_path.exists() {
            return Err(format!("Fichier source introuvable : {}", source));
        }

        let source_canon = std::fs::canonicalize(&source_path).map_err(|e| e.to_string())?;

        if let Some(actif) = self.chemin_actif.borrow().clone() {
            if let Ok(actif_canon) = std::fs::canonicalize(&actif) {
                if actif_canon == source_canon {
                    return Err(
                        "Impossible d'importer la base actuellement ouverte dans elle-meme."
                            .into(),
                    );
                }
            }
        }

        let verif = Connection::open_with_flags(
            &source_canon,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )
        .map_err(|e| {
            format!(
                "Impossible d'ouvrir le fichier a importer (corrompu ?) : {}",
                e
            )
        })?;

        let integrite_source: String = verif
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|e| format!("Vérification de la base source impossible : {}", e))?;
        if integrite_source.to_lowercase() != "ok" {
            return Err(format!("La base source est endommagée : {}", integrite_source));
        }

        let tables_ok: i64 = verif
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type='table'
                   AND name IN ('Personnel','EnregistrementPointage')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if tables_ok < 2 {
            return Err(
                "Le fichier sélectionné n'est pas une base Pointage valide (tables principales manquantes)."
                    .into(),
            );
        }

        let a_ferie: i64 = verif
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='JourFerie'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        let colonnes_personnel: i64 = verif
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('Personnel')
                 WHERE name IN ('Id','Nom','Prenom','Matricule','Telephone','Adresse','Email','Statut','Grade','SituationFamiliale')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if colonnes_personnel < 10 {
            return Err("Le fichier source a un schema Personnel incompatible.".into());
        }

        let colonnes_pointage: i64 = verif
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('EnregistrementPointage')
                 WHERE name IN ('Id','PersonnelId','DatePointage','MatinArrivee','MatinSortie','ApresMidiArrivee','ApresMidiSortie','Observation')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if colonnes_pointage < 8 {
            return Err("Le fichier source a un schema EnregistrementPointage incompatible.".into());
        }

        let a_date_arrivee: i64 = verif
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('Personnel') WHERE name = 'DateArrivee'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        let a_conge: i64 = verif
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='Conge'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        let a_conge_periode: i64 = if a_conge > 0 {
            verif
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('Conge') WHERE name = 'Periode'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?
        } else {
            0
        };

        type LignePersonnel = (
            i64, String, String,
            Option<String>, Option<String>, Option<String>,
            Option<String>, Option<String>, Option<String>, Option<String>,
            Option<String>,
        );
        type LignePointage = (
            i64, i64, String,
            Option<String>, Option<String>, Option<String>, Option<String>,
            Option<String>,
        );
        type LigneConge = (i64, i64, String, String, String);

        let personnel: Vec<LignePersonnel> = {
            let sql = if a_date_arrivee > 0 {
                "SELECT Id, Nom, Prenom, Matricule, Telephone, Adresse, Email, Statut, Grade, SituationFamiliale, DateArrivee
                 FROM Personnel ORDER BY Id"
            } else {
                "SELECT Id, Nom, Prenom, Matricule, Telephone, Adresse, Email, Statut, Grade, SituationFamiliale, NULL
                 FROM Personnel ORDER BY Id"
            };
            let mut stmt = verif.prepare(sql).map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| {
                    let date_arrivee: Option<String> = r.get(10)?;
                    if let Some(date) = date_arrivee.as_deref() {
                        convertir_date_sql(date, 10)?;
                    }
                    Ok((
                        r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                        r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                        date_arrivee,
                    ))
                })
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };

        let pointages: Vec<LignePointage> = {
            let mut stmt = verif
                .prepare(
                    "SELECT Id, PersonnelId, DatePointage,
                            MatinArrivee, MatinSortie, ApresMidiArrivee, ApresMidiSortie, Observation
                     FROM EnregistrementPointage ORDER BY Id",
                )
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| {
                    let date: String = r.get(2)?;
                    convertir_date_sql(&date, 2)?;
                    let matin_arrivee: Option<String> = r.get(3)?;
                    let matin_sortie: Option<String> = r.get(4)?;
                    let apres_midi_arrivee: Option<String> = r.get(5)?;
                    let apres_midi_sortie: Option<String> = r.get(6)?;
                    let ma = convertir_heure_sql(matin_arrivee.clone(), 3)?;
                    let ms = convertir_heure_sql(matin_sortie.clone(), 4)?;
                    let aa = convertir_heure_sql(apres_midi_arrivee.clone(), 5)?;
                    let as_ = convertir_heure_sql(apres_midi_sortie.clone(), 6)?;
                    if let (Some(a), Some(s)) = (ma, ms) {
                        if s < a {
                            return Err(rusqlite::Error::InvalidQuery);
                        }
                    }
                    if let (Some(a), Some(s)) = (aa, as_) {
                        if s < a {
                            return Err(rusqlite::Error::InvalidQuery);
                        }
                    }
                    Ok((
                        r.get(0)?, r.get(1)?, date, matin_arrivee,
                        matin_sortie, apres_midi_arrivee, apres_midi_sortie, r.get(7)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };

        let feries: Vec<(i64, String, String)> = if a_ferie > 0 {
            let mut stmt = verif
                .prepare("SELECT Id, DatePointage, Periode FROM JourFerie ORDER BY Id")
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| {
                    let date: String = r.get(1)?;
                    let periode: String = r.get(2)?;
                    convertir_date_sql(&date, 1)?;
                    if !matches!(periode.as_str(), "jour" | "matin" | "aprem") {
                        return Err(rusqlite::Error::InvalidQuery);
                    }
                    Ok((r.get(0)?, date, periode))
                })
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };

        let conges: Vec<LigneConge> = if a_conge > 0 {
            let sql = if a_conge_periode > 0 {
                "SELECT Id, PersonnelId, DateDebut, DateFin, Periode FROM Conge ORDER BY Id"
            } else {
                "SELECT Id, PersonnelId, DateDebut, DateFin, 'jour' FROM Conge ORDER BY Id"
            };
            let mut stmt = verif.prepare(sql).map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| {
                    let debut: String = r.get(2)?;
                    let fin: String = r.get(3)?;
                    let periode: String = r.get(4)?;
                    let debut_date = convertir_date_sql(&debut, 2)?;
                    let fin_date = convertir_date_sql(&fin, 3)?;
                    if fin_date < debut_date
                        || !matches!(periode.as_str(), "jour" | "matin" | "aprem")
                    {
                        return Err(rusqlite::Error::InvalidQuery);
                    }
                    Ok((r.get(0)?, r.get(1)?, debut, fin, periode))
                })
                .map_err(|e| e.to_string())?;
            iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };

        let parametres: Vec<(String, Option<String>)> = {
            let existe: i64 = verif
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='Parametre'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if existe == 0 {
                Vec::new()
            } else {
                let mut stmt = verif
                    .prepare("SELECT Cle, Valeur FROM Parametre")
                    .map_err(|e| e.to_string())?;
                let iter = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| e.to_string())?;
                iter.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
            }
        };

        drop(verif);

        let _ = self.sauvegarde_avant_import()?;

        self.with_conn(|conn| {
            conn.execute_batch("BEGIN IMMEDIATE").map_err(|e| e.to_string())?;

            let resultat = (|| -> Result<(), String> {
                let mut personnel_locaux_par_identite: HashMap<(String, String, Option<String>), i64> =
                    HashMap::new();
                let mut ids_personnel_locaux: HashSet<i64> = HashSet::new();
                {
                    let mut stmt = conn
                        .prepare("SELECT Id, Nom, Prenom, Matricule FROM Personnel")
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map([], |r| {
                            Ok((
                                r.get::<_, i64>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, Option<String>>(3)?,
                            ))
                        })
                        .map_err(|e| e.to_string())?;
                    for item in iter {
                        let (id, nom, prenom, matricule) = item.map_err(|e| e.to_string())?;
                        ids_personnel_locaux.insert(id);
                        let cle = (
                            nom.trim().to_lowercase(),
                            prenom.trim().to_lowercase(),
                            matricule.map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty()),
                        );
                        personnel_locaux_par_identite.entry(cle).or_insert(id);
                    }
                }

                let mut cles_pointage_locales: HashSet<(i64, String)> = {
                    let mut stmt = conn
                        .prepare("SELECT PersonnelId, DatePointage FROM EnregistrementPointage")
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                        .map_err(|e| e.to_string())?;
                    let mut set = HashSet::new();
                    for item in iter {
                        set.insert(item.map_err(|e| e.to_string())?);
                    }
                    set
                };

                let mut cles_ferie_locales: HashSet<(String, String)> = {
                    let mut stmt = conn
                        .prepare("SELECT DatePointage, Periode FROM JourFerie")
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                        .map_err(|e| e.to_string())?;
                    let mut set = HashSet::new();
                    for item in iter {
                        set.insert(item.map_err(|e| e.to_string())?);
                    }
                    set
                };

                let mut cles_conge_locales: HashSet<(i64, String, String, String)> = {
                    let mut stmt = conn
                        .prepare("SELECT PersonnelId, DateDebut, DateFin, Periode FROM Conge")
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map([], |r| {
                            Ok((
                                r.get::<_, i64>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, String>(3)?,
                            ))
                        })
                        .map_err(|e| e.to_string())?;
                    let mut set = HashSet::new();
                    for item in iter {
                        set.insert(item.map_err(|e| e.to_string())?);
                    }
                    set
                };

                let cles_param_locales: HashSet<String> = {
                    let mut stmt = conn
                        .prepare("SELECT Cle FROM Parametre")
                        .map_err(|e| e.to_string())?;
                    let iter = stmt
                        .query_map([], |r| r.get::<_, String>(0))
                        .map_err(|e| e.to_string())?;
                    let mut set = HashSet::new();
                    for item in iter {
                        set.insert(item.map_err(|e| e.to_string())?);
                    }
                    set
                };

                let mut map_id_personnel: HashMap<i64, i64> = HashMap::new();
                let mut ids_personnel_effectifs: HashSet<i64> = ids_personnel_locaux.clone();

                {
                    let mut stmt_avec_id = conn
                        .prepare(
                            "INSERT INTO Personnel
                             (Id, Nom, Prenom, Matricule, Telephone, Adresse, Email, Statut, Grade, SituationFamiliale, DateArrivee)
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                        )
                        .map_err(|e| e.to_string())?;
                    let mut stmt_sans_id = conn
                        .prepare(
                            "INSERT INTO Personnel
                             (Nom, Prenom, Matricule, Telephone, Adresse, Email, Statut, Grade, SituationFamiliale, DateArrivee)
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                        )
                        .map_err(|e| e.to_string())?;

                    for p in &personnel {
                        let cle_identite = (
                            p.1.trim().to_lowercase(),
                            p.2.trim().to_lowercase(),
                            p.3.as_ref().map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty()),
                        );

                        if let Some(&id_existant) = personnel_locaux_par_identite.get(&cle_identite) {
                            map_id_personnel.insert(p.0, id_existant);
                            continue;
                        }

                        if ids_personnel_effectifs.contains(&p.0) {
                            stmt_sans_id
                                .execute(params![
                                    p.1, p.2, p.3, p.4, p.5, p.6, p.7, p.8, p.9, p.10
                                ])
                                .map_err(|e| e.to_string())?;
                            let nouvel_id = conn.last_insert_rowid();
                            ids_personnel_effectifs.insert(nouvel_id);
                            personnel_locaux_par_identite.insert(cle_identite, nouvel_id);
                            map_id_personnel.insert(p.0, nouvel_id);
                        } else {
                            stmt_avec_id
                                .execute(params![
                                    p.0, p.1, p.2, p.3, p.4, p.5, p.6, p.7, p.8, p.9, p.10
                                ])
                                .map_err(|e| e.to_string())?;
                            ids_personnel_effectifs.insert(p.0);
                            personnel_locaux_par_identite.insert(cle_identite, p.0);
                            map_id_personnel.insert(p.0, p.0);
                        }
                    }
                }

                {
                    let mut stmt = conn
                        .prepare(
                            "INSERT INTO EnregistrementPointage
                             (PersonnelId, DatePointage,
                              MatinArrivee, MatinSortie, ApresMidiArrivee, ApresMidiSortie, Observation)
                             VALUES (?1,?2,?3,?4,?5,?6,?7)",
                        )
                        .map_err(|e| e.to_string())?;
                    for pt in &pointages {
                        let pid_cible = match map_id_personnel.get(&pt.1).copied() {
                            Some(id) => id,
                            None => {
                                return Err(format!(
                                    "Le pointage {} référence un employé absent de la base source. Import annulé.",
                                    pt.0
                                ));
                            }
                        };
                        let cle = (pid_cible, pt.2.clone());
                        if cles_pointage_locales.contains(&cle) {
                            continue;
                        }
                        stmt.execute(params![
                            pid_cible, pt.2, pt.3, pt.4, pt.5, pt.6, pt.7
                        ])
                        .map_err(|e| format!("Import du pointage {} impossible : {}", pt.0, e))?;
                        cles_pointage_locales.insert(cle);
                    }
                }

                {
                    let mut stmt = conn
                        .prepare("INSERT INTO JourFerie (DatePointage, Periode) VALUES (?1,?2)")
                        .map_err(|e| e.to_string())?;
                    for f in &feries {
                        let cle = (f.1.clone(), f.2.clone());
                        if cles_ferie_locales.contains(&cle) {
                            continue;
                        }
                        stmt.execute(params![f.1, f.2])
                            .map_err(|e| format!("Import du jour férié {} impossible : {}", f.0, e))?;
                        cles_ferie_locales.insert(cle);
                    }
                }

                {
                    let mut stmt = conn
                        .prepare(
                            "INSERT INTO Conge (PersonnelId, DateDebut, DateFin, Periode) VALUES (?1,?2,?3,?4)",
                        )
                        .map_err(|e| e.to_string())?;
                    for c in &conges {
                        let pid_cible = match map_id_personnel.get(&c.1).copied() {
                            Some(id) => id,
                            None => {
                                return Err(format!(
                                    "Le congé {} référence un employé absent de la base source. Import annulé.",
                                    c.0
                                ));
                            }
                        };

                        let cle = (pid_cible, c.2.clone(), c.3.clone(), c.4.clone());
                        if cles_conge_locales.contains(&cle) {
                            continue;
                        }

                        let chevauchement: i64 = conn
                            .query_row(
                                "SELECT COUNT(*) FROM Conge
                                 WHERE PersonnelId = ?1
                                   AND DateDebut <= ?2
                                   AND DateFin >= ?3
                                   AND (Periode = 'jour' OR ?4 = 'jour' OR Periode = ?4)",
                                params![pid_cible, c.3, c.2, c.4],
                                |r| r.get(0),
                            )
                            .map_err(|e| e.to_string())?;
                        if chevauchement > 0 {
                            continue;
                        }

                        stmt.execute(params![pid_cible, c.2, c.3, c.4])
                            .map_err(|e| format!("Import du congé {} impossible : {}", c.0, e))?;
                        cles_conge_locales.insert(cle);
                    }
                }

                {
                    let mut stmt = conn
                        .prepare("INSERT INTO Parametre (Cle, Valeur) VALUES (?1,?2)")
                        .map_err(|e| e.to_string())?;
                    for p in &parametres {
                        if cles_param_locales.contains(&p.0) {
                            continue;
                        }
                        stmt.execute(params![p.0, p.1])
                            .map_err(|e| format!("Import du paramètre {} impossible : {}", p.0, e))?;
                    }
                    conn.execute(
                        "INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES ('NomEntreprise','Pointage')",
                        [],
                    )
                    .map_err(|e| e.to_string())?;
                    for (cle, val) in [
                        ("WhatsappDestinataire", ""),
                        ("HoraireMatinArrivee", "08:00"),
                        ("HoraireMatinSortie", "12:00"),
                        ("HoraireApremArrivee", "14:00"),
                        ("HoraireApremSortie", "16:00"),
                    ] {
                        conn.execute(
                            "INSERT OR IGNORE INTO Parametre (Cle, Valeur) VALUES (?1, ?2)",
                            params![cle, val],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }

                let max_personnel: i64 = conn
                    .query_row("SELECT COALESCE(MAX(Id), 0) FROM Personnel", [], |r| r.get(0))
                    .map_err(|e| e.to_string())?;
                let max_pointage: i64 = conn
                    .query_row(
                        "SELECT COALESCE(MAX(Id), 0) FROM EnregistrementPointage",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                let max_ferie: i64 = conn
                    .query_row("SELECT COALESCE(MAX(Id), 0) FROM JourFerie", [], |r| r.get(0))
                    .map_err(|e| e.to_string())?;
                let max_conge: i64 = conn
                    .query_row("SELECT COALESCE(MAX(Id), 0) FROM Conge", [], |r| r.get(0))
                    .map_err(|e| e.to_string())?;

                for (table, maxid) in [
                    ("Personnel", max_personnel),
                    ("EnregistrementPointage", max_pointage),
                    ("JourFerie", max_ferie),
                    ("Conge", max_conge),
                ] {
                    let exists: i64 = conn
                        .query_row(
                            "SELECT COUNT(*) FROM sqlite_sequence WHERE name = ?1",
                            params![table],
                            |r| r.get(0),
                        )
                        .map_err(|e| e.to_string())?;
                    if exists > 0 {
                        conn.execute(
                            "UPDATE sqlite_sequence SET seq = MAX(seq, ?1) WHERE name = ?2",
                            params![maxid, table],
                        )
                        .map_err(|e| e.to_string())?;
                    } else {
                        conn.execute(
                            "INSERT INTO sqlite_sequence (name, seq) VALUES (?1, ?2)",
                            params![table, maxid],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }

                Ok(())
            })();

            match resultat {
                Ok(_) => {
                    conn.execute_batch("COMMIT").map_err(|e| e.to_string())?;
                    Ok(())
                }
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    Err(e)
                }
            }
        })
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

#[cfg(test)]
mod tests_notation_horaires {
    use super::*;

    fn h(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn regles_matin_arrivee_et_depart() {
        assert_eq!(note_matin_arrivee_5(h(6, 0)), 5.0);
        assert_eq!(note_matin_arrivee_5(h(7, 0)), 5.0);
        assert_eq!(note_matin_arrivee_5(h(8, 15)), 5.0);
        assert_eq!(note_matin_arrivee_5(h(8, 16)), 0.0);
        assert_eq!(note_matin_sortie_5(h(11, 44)), 0.0);
        assert_eq!(note_matin_sortie_5(h(11, 45)), 5.0);
    }

    #[test]
    fn regles_apres_midi_arrivee_et_depart() {
        assert_eq!(note_aprem_arrivee_5(h(6, 0)), 5.0);
        assert_eq!(note_aprem_arrivee_5(h(14, 15)), 5.0);
        assert_eq!(note_aprem_arrivee_5(h(14, 16)), 0.0);
        assert_eq!(note_aprem_sortie_5(h(15, 44)), 0.0);
        assert_eq!(note_aprem_sortie_5(h(15, 45)), 5.0);
    }
}
