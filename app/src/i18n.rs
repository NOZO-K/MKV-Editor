//! Every text of the interface. Each key lists one translation per language, in the order of
//! `Lang`, so that a missing one does not compile. `{name}` marks a value inserted by `fill`.
//! Details reported by the engine (damaged file, system errors) stay in English.

use std::fmt::Display;

const LANGUAGES: usize = 6;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    English,
    French,
    German,
    Spanish,
    Italian,
    Portuguese,
}

/// Replaces each `{name}` of `template` by its value.
pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    values.iter().fold(template.to_string(), |text, (name, value)| text.replace(&format!("{{{name}}}"), &value.to_string()))
}

macro_rules! strings {
    ($($key:ident: [$($text:literal),+ $(,)?],)*) => {
        impl Lang {
            $(pub fn $key(self) -> &'static str {
                const TEXTS: [&str; LANGUAGES] = [$($text),+];
                TEXTS[self as usize]
            })*
        }

        /// Every key with its translations.
        #[cfg(test)]
        const ALL_TEXTS: &[(&str, [&str; LANGUAGES])] = &[$((stringify!($key), [$($text),+])),*];
    };
}

impl Lang {
    pub const ALL: [Lang; LANGUAGES] =
        [Lang::English, Lang::French, Lang::German, Lang::Spanish, Lang::Italian, Lang::Portuguese];

    /// ISO 639-1 code, as saved in the preferences.
    pub fn code(self) -> &'static str {
        ["en", "fr", "de", "es", "it", "pt"][self as usize]
    }

    /// The name of the language in that language, for the selector.
    pub fn native_name(self) -> &'static str {
        ["English", "Français", "Deutsch", "Español", "Italiano", "Português"][self as usize]
    }

    /// From a locale name such as "fr-FR" or "pt_BR.UTF-8".
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let primary = locale.trim().split(['-', '_', '.']).next()?.to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// A file size with the unit and decimal mark of the language.
    pub fn size(self, bytes: u64) -> String {
        let size = edit::human_size(bytes);
        match self {
            Lang::English => size,
            Lang::French => size.replace('.', ",").replace('B', "o"),
            _ => size.replace('.', ","),
        }
    }

    /// "2 edited, 1 added": the pending changes, leaving out what there is none of.
    pub fn changes(self, edited: usize, added: usize, deleted: usize) -> String {
        [(edited, self.n_edited()), (added, self.n_added()), (deleted, self.n_deleted())]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, text)| fill(text, &[("n", &n)]))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

// Order: English, French, German, Spanish, Italian, Portuguese (Brazil).
strings! {
    // Toolbar
    open: ["📂 Open…", "📂 Ouvrir…", "📂 Öffnen…", "📂 Abrir…", "📂 Apri…", "📂 Abrir…"],
    undo: ["↺ Undo", "↺ Annuler", "↺ Rückgängig", "↺ Deshacer", "↺ Annulla", "↺ Desfazer"],
    redo: ["↻ Redo", "↻ Rétablir", "↻ Wiederholen", "↻ Rehacer", "↻ Ripeti", "↻ Refazer"],
    either: ["{a} or {b}", "{a} ou {b}", "{a} oder {b}", "{a} o {b}", "{a} o {b}", "{a} ou {b}"],
    add_line: ["➕ Add line", "➕ Ajouter une ligne", "➕ Neue Zeile", "➕ Añadir línea", "➕ Aggiungi riga", "➕ Nova linha"],
    delete_n: ["🗑 Delete ({n})", "🗑 Supprimer ({n})", "🗑 Löschen ({n})", "🗑 Eliminar ({n})", "🗑 Elimina ({n})", "🗑 Excluir ({n})"],
    delete_n_hint: [
        "Mark the ticked lines for deletion",
        "Marquer les lignes cochées comme à supprimer",
        "Angehakte Zeilen zum Löschen vormerken",
        "Marcar las líneas seleccionadas para eliminarlas",
        "Segna le righe selezionate da eliminare",
        "Marcar as linhas selecionadas para exclusão",
    ],
    search: ["🔍 Search", "🔍 Rechercher", "🔍 Suchen", "🔍 Buscar", "🔍 Cerca", "🔍 Buscar"],
    export: ["📤 Export…", "📤 Exporter…", "📤 Exportieren…", "📤 Exportar…", "📤 Esporta…", "📤 Exportar…"],
    export_hint: [
        "Save this track as a subtitle file (UTF-8)",
        "Enregistrer cette piste dans un fichier de sous-titres (UTF-8)",
        "Diese Spur als Untertiteldatei speichern (UTF-8)",
        "Guardar esta pista como archivo de subtítulos (UTF-8)",
        "Salva questa traccia come file di sottotitoli (UTF-8)",
        "Salvar esta faixa como arquivo de legendas (UTF-8)",
    ],
    subtitle_files: ["Subtitles", "Sous-titres", "Untertitel", "Subtítulos", "Sottotitoli", "Legendas"],
    discard: ["Discard changes", "Tout abandonner", "Verwerfen", "Descartar todo", "Scarta tutto", "Descartar tudo"],
    save: ["💾 Save", "💾 Enregistrer", "💾 Speichern", "💾 Guardar", "💾 Salva", "💾 Salvar"],
    encoding: ["Encoding:", "Encodage\u{a0}:", "Kodierung:", "Codificación:", "Codifica:", "Codificação:"],
    locked: [
        "Save or discard your changes to switch track or encoding.",
        "Enregistrez ou abandonnez vos modifications pour changer de piste ou d'encodage.",
        "Änderungen speichern oder verwerfen, um Spur oder Kodierung zu wechseln.",
        "Guarde o descarte los cambios para cambiar de pista o de codificación.",
        "Salva o scarta le modifiche per cambiare traccia o codifica.",
        "Salve ou descarte as alterações para trocar de faixa ou codificação.",
    ],
    try_encoding: [
        "⚠ invalid bytes in {enc} — try {hint}",
        "⚠ octets invalides en {enc} — essayer {hint}",
        "⚠ ungültige Bytes in {enc} — {hint} versuchen",
        "⚠ bytes no válidos en {enc} — probar {hint}",
        "⚠ byte non validi in {enc} — prova {hint}",
        "⚠ bytes inválidos em {enc} — tentar {hint}",
    ],
    language: ["Language", "Langue", "Sprache", "Idioma", "Lingua", "Idioma"],
    // Search bar
    find: ["Find", "Rechercher", "Suchen", "Buscar", "Trova", "Localizar"],
    replace_with: ["Replace with", "Remplacer par", "Ersetzen durch", "Reemplazar por", "Sostituisci con", "Substituir por"],
    match_case: [
        "Match case",
        "Respecter la casse",
        "Groß-/Kleinschreibung",
        "Distinguir mayúsculas",
        "Maiuscole/minuscole",
        "Diferenciar maiúsculas",
    ],
    only_matching: ["Only matching lines", "Résultats seulement", "Nur Treffer", "Solo coincidencias", "Solo corrispondenze", "Só correspondências"],
    replace_all: ["Replace all", "Tout remplacer", "Alle ersetzen", "Reemplazar todo", "Sostituisci tutto", "Substituir tudo"],
    close: ["✖ Close", "✖ Fermer", "✖ Schließen", "✖ Cerrar", "✖ Chiudi", "✖ Fechar"],
    matches: [
        "{hits} match(es) in {lines} line(s)",
        "{hits} résultat(s) dans {lines} ligne(s)",
        "{hits} Treffer in {lines} Zeile(n)",
        "{hits} resultado(s) en {lines} línea(s)",
        "Risultati: {hits}, righe: {lines}",
        "{hits} resultado(s) em {lines} linha(s)",
    ],
    // List
    select_all: ["Select all", "Tout sélectionner", "Alle auswählen", "Seleccionar todo", "Seleziona tutto", "Selecionar tudo"],
    col_time: ["Time", "Temps", "Zeit", "Tiempo", "Tempo", "Tempo"],
    col_text: ["Text", "Texte", "Text", "Texto", "Testo", "Texto"],
    col_status: ["Status", "État", "Status", "Estado", "Stato", "Estado"],
    line_count: ["{n} line(s)", "{n} ligne(s)", "{n} Zeile(n)", "{n} línea(s)", "Righe: {n}", "{n} linha(s)"],
    shown_of: [
        "{shown} of {total} line(s) shown",
        "{shown} ligne(s) affichée(s) sur {total}",
        "{shown} von {total} Zeile(n) angezeigt",
        "{shown} de {total} línea(s) visibles",
        "Righe visibili: {shown} di {total}",
        "{shown} de {total} linha(s) exibidas",
    ],
    hidden_ticked: [
        "{n} ticked line(s) hidden by the filter",
        "{n} ligne(s) cochée(s) masquée(s) par le filtre",
        "{n} angehakte Zeile(n) durch den Filter verborgen",
        "{n} línea(s) seleccionada(s) oculta(s) por el filtro",
        "Righe selezionate nascoste dal filtro: {n}",
        "{n} linha(s) selecionada(s) oculta(s) pelo filtro",
    ],
    shift_hint: [
        "Shift+click ticks a range",
        "Maj+clic coche une plage",
        "Umschalt+Klick hakt einen Bereich an",
        "Mayús+clic selecciona un intervalo",
        "Maiusc+clic seleziona un intervallo",
        "Shift+clique seleciona um intervalo",
    ],
    select_line: ["Select line {n}", "Sélectionner la ligne {n}", "Zeile {n} auswählen", "Seleccionar la línea {n}", "Seleziona la riga {n}", "Selecionar a linha {n}"],
    delete_line: ["Delete line {n}", "Supprimer la ligne {n}", "Zeile {n} löschen", "Eliminar la línea {n}", "Elimina la riga {n}", "Excluir a linha {n}"],
    restore_line: ["Restore line {n}", "Restaurer la ligne {n}", "Zeile {n} wiederherstellen", "Restaurar la línea {n}", "Ripristina la riga {n}", "Restaurar a linha {n}"],
    add_after: [
        "Add a line after line {n}",
        "Ajouter une ligne après la ligne {n}",
        "Neue Zeile nach Zeile {n}",
        "Añadir una línea después de la línea {n}",
        "Aggiungi una riga dopo la riga {n}",
        "Adicionar uma linha depois da linha {n}",
    ],
    add_after_new: [
        "Add a line after this new line",
        "Ajouter une ligne après cette nouvelle ligne",
        "Neue Zeile nach dieser neuen Zeile",
        "Añadir una línea después de esta línea nueva",
        "Aggiungi una riga dopo questa nuova riga",
        "Adicionar uma linha depois desta nova linha",
    ],
    remove_new: ["Remove new line", "Retirer la nouvelle ligne", "Neue Zeile entfernen", "Quitar la línea nueva", "Rimuovi la nuova riga", "Remover a nova linha"],
    start_new: ["Start of new line", "Début de la nouvelle ligne", "Beginn der neuen Zeile", "Inicio de la línea nueva", "Inizio della nuova riga", "Início da nova linha"],
    end_new: ["End of new line", "Fin de la nouvelle ligne", "Ende der neuen Zeile", "Fin de la línea nueva", "Fine della nuova riga", "Fim da nova linha"],
    text_new: ["Text of new line", "Texte de la nouvelle ligne", "Text der neuen Zeile", "Texto de la línea nueva", "Testo della nuova riga", "Texto da nova linha"],
    text_hint: ["Subtitle text", "Texte du sous-titre", "Untertiteltext", "Texto del subtítulo", "Testo del sottotitolo", "Texto da legenda"],
    status_edited: ["• Edited", "• Modifiée", "• Geändert", "• Modificada", "• Modificata", "• Modificada"],
    status_new: ["+ New", "+ Nouvelle", "+ Neu", "+ Nueva", "+ Nuova", "+ Nova"],
    status_deleted: ["× Deleted", "× Supprimée", "× Gelöscht", "× Eliminada", "× Eliminata", "× Excluída"],
    status_longer: ["⚠ Longer", "⚠ Plus longue", "⚠ Länger", "⚠ Más larga", "⚠ Più lunga", "⚠ Mais longa"],
    status_not_in: [
        "⚠ '{ch}' not in {enc}",
        "⚠ '{ch}' absent de {enc}",
        "⚠ '{ch}' nicht in {enc}",
        "⚠ '{ch}' no está en {enc}",
        "⚠ '{ch}' assente in {enc}",
        "⚠ '{ch}' ausente em {enc}",
    ],
    status_bad_bytes: ["⚠ Invalid bytes", "⚠ Octets invalides", "⚠ Ungültige Bytes", "⚠ Bytes no válidos", "⚠ Byte non validi", "⚠ Bytes inválidos"],
    status_times: ["⚠ Check times", "⚠ Temps à revoir", "⚠ Zeiten prüfen", "⚠ Revisar tiempos", "⚠ Controlla tempi", "⚠ Ver tempos"],
    tip_in_place: [
        "{len} of {cap} bytes: written in place.",
        "{len} octets sur {cap}\u{a0}: écrit sur place.",
        "{len} von {cap} Bytes: wird an Ort und Stelle geschrieben.",
        "{len} de {cap} bytes: se escribe en el mismo sitio.",
        "{len} di {cap} byte: scrittura sul posto.",
        "{len} de {cap} bytes: gravado no mesmo lugar.",
    ],
    tip_longer: [
        "{len} bytes for {cap} available: the end of the file will be shifted.",
        "{len} octets pour {cap} disponibles\u{a0}: la fin du fichier sera décalée.",
        "{len} Bytes bei {cap} verfügbaren: Das Dateiende wird verschoben.",
        "{len} bytes para {cap} disponibles: se desplazará el final del archivo.",
        "{len} byte per {cap} disponibili: la fine del file sarà spostata.",
        "{len} bytes para {cap} disponíveis: o final do arquivo será deslocado.",
    ],
    tip_bad_bytes: [
        "Pick the right encoding to read this line.",
        "Choisissez le bon encodage pour lire cette ligne.",
        "Die richtige Kodierung wählen, um diese Zeile zu lesen.",
        "Elija la codificación correcta para leer esta línea.",
        "Scegli la codifica corretta per leggere questa riga.",
        "Escolha a codificação correta para ler esta linha.",
    ],
    tip_times: [
        "Use h:mm:ss.mmm, with the end after the start.",
        "Format h:mm:ss.mmm, la fin après le début.",
        "Format h:mm:ss.mmm, Ende nach Beginn.",
        "Formato h:mm:ss.mmm, con el fin después del inicio.",
        "Formato h:mm:ss.mmm, con la fine dopo l'inizio.",
        "Formato h:mm:ss.mmm, com o fim depois do início.",
    ],
    // Empty window
    empty_title: [
        "Drop an .mkv file here",
        "Déposez un fichier .mkv ici",
        ".mkv-Datei hier ablegen",
        "Suelte aquí un archivo .mkv",
        "Trascina qui un file .mkv",
        "Solte um arquivo .mkv aqui",
    ],
    empty_hint: [
        "to edit its text subtitles (SRT, ASS, WebVTT)",
        "pour modifier ses sous-titres texte (SRT, ASS, WebVTT)",
        "um die Textuntertitel zu bearbeiten (SRT, ASS, WebVTT)",
        "para editar sus subtítulos de texto (SRT, ASS, WebVTT)",
        "per modificarne i sottotitoli testuali (SRT, ASS, WebVTT)",
        "para editar as legendas de texto (SRT, ASS, WebVTT)",
    ],
    open_file: ["Open a file…", "Ouvrir un fichier…", "Datei öffnen…", "Abrir un archivo…", "Apri un file…", "Abrir um arquivo…"],
    empty_note: [
        "Changes are written straight into the file: the video is never re-encoded.",
        "Les modifications sont écrites directement dans le fichier\u{a0}: la vidéo n'est jamais réencodée.",
        "Änderungen werden direkt in die Datei geschrieben: Das Video wird nie neu kodiert.",
        "Los cambios se escriben directamente en el archivo: el vídeo nunca se recodifica.",
        "Le modifiche vengono scritte direttamente nel file: il video non viene mai ricodificato.",
        "As alterações são gravadas direto no arquivo: o vídeo nunca é recodificado.",
    ],
    // Status bar and messages
    idle_hint: [
        "Changes stay here until you save them.",
        "Les modifications restent ici jusqu'à l'enregistrement.",
        "Änderungen bleiben hier, bis Sie speichern.",
        "Los cambios se quedan aquí hasta que los guarde.",
        "Le modifiche restano qui finché non le salvi.",
        "As alterações ficam aqui até você salvar.",
    ],
    pending: [
        "To save: {what}. {effect}",
        "À enregistrer\u{a0}: {what}. {effect}",
        "Zu speichern: {what}. {effect}",
        "Por guardar: {what}. {effect}",
        "Da salvare: {what}. {effect}",
        "A salvar: {what}. {effect}",
    ],
    n_edited: ["{n} edited", "{n} modifiée(s)", "{n} geändert", "{n} modificada(s)", "modificate: {n}", "{n} modificada(s)"],
    n_added: ["{n} added", "{n} ajoutée(s)", "{n} neu", "{n} añadida(s)", "aggiunte: {n}", "{n} adicionada(s)"],
    n_deleted: ["{n} deleted", "{n} supprimée(s)", "{n} gelöscht", "{n} eliminada(s)", "eliminate: {n}", "{n} excluída(s)"],
    effect_none: ["Nothing to write.", "Rien à écrire.", "Nichts zu schreiben.", "Nada que escribir.", "Niente da scrivere.", "Nada a gravar."],
    effect_in_place: [
        "Written in place ({bytes}): the file size does not change.",
        "Écriture sur place ({bytes})\u{a0}: la taille du fichier ne change pas.",
        "Schreiben an Ort und Stelle ({bytes}): Die Dateigröße bleibt gleich.",
        "Escritura en el mismo sitio ({bytes}): el tamaño del archivo no cambia.",
        "Scrittura sul posto ({bytes}): la dimensione del file non cambia.",
        "Gravação no mesmo lugar ({bytes}): o tamanho do arquivo não muda.",
    ],
    effect_rewrite: [
        "The end of the file will be shifted: {size} rewritten, using as much temporary disk space; the file goes from {from} to {to}.",
        "La fin du fichier sera décalée\u{a0}: {size} à réécrire, avec autant d'espace disque temporaire\u{a0}; le fichier passe de {from} à {to}.",
        "Das Dateiende wird verschoben: {size} werden neu geschrieben, mit ebenso viel temporärem Speicherplatz; die Dateigröße ändert sich von {from} auf {to}.",
        "Se desplazará el final del archivo: {size} por reescribir, con el mismo espacio temporal en disco; el archivo pasa de {from} a {to}.",
        "La fine del file sarà spostata: {size} da riscrivere, con altrettanto spazio temporaneo su disco; il file passa da {from} a {to}.",
        "O final do arquivo será deslocado: {size} a regravar, usando o mesmo espaço temporário em disco; o arquivo passa de {from} para {to}.",
    ],
    saved_in_place: [
        "Saved: {what}. {changed} of {total} bytes changed, file size unchanged.",
        "Enregistré\u{a0}: {what}. {changed} octets modifiés sur {total}, taille du fichier inchangée.",
        "Gespeichert: {what}. {changed} von {total} Bytes geändert, Dateigröße unverändert.",
        "Guardado: {what}. {changed} de {total} bytes cambiados, tamaño del archivo sin cambios.",
        "Salvato: {what}. {changed} di {total} byte modificati, dimensione del file invariata.",
        "Salvo: {what}. {changed} de {total} bytes alterados, tamanho do arquivo inalterado.",
    ],
    saved_rewrite: [
        "Saved: {what}. End of the file shifted ({size} rewritten; {from} to {to}).",
        "Enregistré\u{a0}: {what}. Fin du fichier décalée ({size} réécrits\u{a0}; de {from} à {to}).",
        "Gespeichert: {what}. Dateiende verschoben ({size} neu geschrieben; von {from} auf {to}).",
        "Guardado: {what}. Final del archivo desplazado ({size} reescritos; de {from} a {to}).",
        "Salvato: {what}. Fine del file spostata ({size} riscritti; da {from} a {to}).",
        "Salvo: {what}. Final do arquivo deslocado ({size} regravados; de {from} para {to}).",
    ],
    saved_nothing: ["Nothing to save.", "Rien à enregistrer.", "Nichts zu speichern.", "Nada que guardar.", "Niente da salvare.", "Nada a salvar."],
    unsaved_open: [
        "There are unsaved changes: save or discard them before opening another file.",
        "Des modifications ne sont pas enregistrées\u{a0}: enregistrez-les ou abandonnez-les avant d'ouvrir un autre fichier.",
        "Es gibt ungespeicherte Änderungen: Vor dem Öffnen einer anderen Datei speichern oder verwerfen.",
        "Hay cambios sin guardar: guárdelos o descártelos antes de abrir otro archivo.",
        "Ci sono modifiche non salvate: salvale o scartale prima di aprire un altro file.",
        "Há alterações não salvas: salve-as ou descarte-as antes de abrir outro arquivo.",
    ],
    not_mkv: [
        "'{path}' is not an .mkv file: only .mkv files are accepted.",
        "«\u{a0}{path}\u{a0}» n'est pas un fichier .mkv\u{a0}: seuls les fichiers .mkv sont acceptés.",
        "'{path}' ist keine .mkv-Datei: Nur .mkv-Dateien werden akzeptiert.",
        "'{path}' no es un archivo .mkv: solo se admiten archivos .mkv.",
        "'{path}' non è un file .mkv: sono accettati solo file .mkv.",
        "'{path}' não é um arquivo .mkv: somente arquivos .mkv são aceitos.",
    ],
    rolled_back: [
        "An interrupted write was rolled back (file restored).",
        "Une écriture interrompue a été annulée (fichier restauré).",
        "Ein unterbrochener Schreibvorgang wurde rückgängig gemacht (Datei wiederhergestellt).",
        "Se ha revertido una escritura interrumpida (archivo restaurado).",
        "Una scrittura interrotta è stata annullata (file ripristinato).",
        "Uma gravação interrompida foi revertida (arquivo restaurado).",
    ],
    completed: [
        "An interrupted write was completed automatically.",
        "Une écriture interrompue a été terminée automatiquement.",
        "Ein unterbrochener Schreibvorgang wurde automatisch abgeschlossen.",
        "Se ha completado automáticamente una escritura interrumpida.",
        "Una scrittura interrotta è stata completata automaticamente.",
        "Uma gravação interrompida foi concluída automaticamente.",
    ],
    journal_failed: [
        "Could not recover from the journal: {e}",
        "Reprise depuis le journal impossible\u{a0}: {e}",
        "Wiederherstellung aus dem Journal fehlgeschlagen: {e}",
        "No se pudo recuperar desde el diario: {e}",
        "Impossibile ripristinare dal journal: {e}",
        "Não foi possível recuperar pelo diário: {e}",
    ],
    rejected: ["File rejected: {e}", "Fichier refusé\u{a0}: {e}", "Datei abgelehnt: {e}", "Archivo rechazado: {e}", "File rifiutato: {e}", "Arquivo recusado: {e}"],
    only_encoded_tracks: [
        "The text subtitle tracks of this file are compressed or encrypted, which is not supported.",
        "Les pistes de sous-titres texte de ce fichier sont compressées ou chiffrées, ce qui n'est pas pris en charge.",
        "Die Textuntertitelspuren dieser Datei sind komprimiert oder verschlüsselt, was nicht unterstützt wird.",
        "Las pistas de subtítulos de texto de este archivo están comprimidas o cifradas, y eso no se admite.",
        "Le tracce di sottotitoli testuali di questo file sono compresse o cifrate: non sono supportate.",
        "As faixas de legendas de texto deste arquivo estão compactadas ou criptografadas, o que não é suportado.",
    ],
    no_text_track: [
        "This file has no text subtitle track (SRT/ASS/WebVTT).",
        "Ce fichier n'a aucune piste de sous-titres texte (SRT/ASS/WebVTT).",
        "Diese Datei hat keine Textuntertitelspur (SRT/ASS/WebVTT).",
        "Este archivo no tiene ninguna pista de subtítulos de texto (SRT/ASS/WebVTT).",
        "Questo file non ha tracce di sottotitoli testuali (SRT/ASS/WebVTT).",
        "Este arquivo não tem nenhuma faixa de legendas de texto (SRT/ASS/WebVTT).",
    ],
    skipped_tracks: [
        "{n} compressed or encrypted subtitle track(s) are not shown: editing them is not supported.",
        "{n} piste(s) de sous-titres compressée(s) ou chiffrée(s) non affichée(s)\u{a0}: leur modification n'est pas prise en charge.",
        "{n} komprimierte oder verschlüsselte Untertitelspur(en) ausgeblendet: Bearbeiten wird nicht unterstützt.",
        "No se muestran {n} pista(s) de subtítulos comprimidas o cifradas: no se pueden editar.",
        "Tracce di sottotitoli compresse o cifrate non mostrate: {n}. La loro modifica non è supportata.",
        "{n} faixa(s) de legendas compactadas ou criptografadas não são exibidas: não é possível editá-las.",
    ],
    detected: [
        "Encoding detected: {enc}. If the text looks wrong, pick another one in the list.",
        "Encodage détecté\u{a0}: {enc}. Si le texte paraît incorrect, choisissez-en un autre dans la liste.",
        "Erkannte Kodierung: {enc}. Falls der Text falsch aussieht, eine andere aus der Liste wählen.",
        "Codificación detectada: {enc}. Si el texto se ve mal, elija otra en la lista.",
        "Codifica rilevata: {enc}. Se il testo sembra errato, scegline un'altra dall'elenco.",
        "Codificação detectada: {enc}. Se o texto parecer errado, escolha outra na lista.",
    ],
    read_failed: [
        "Could not read the subtitles: {e}",
        "Lecture des sous-titres impossible\u{a0}: {e}",
        "Untertitel konnten nicht gelesen werden: {e}",
        "No se pudieron leer los subtítulos: {e}",
        "Impossibile leggere i sottotitoli: {e}",
        "Não foi possível ler as legendas: {e}",
    ],
    track_missing: ["Track not found.", "Piste introuvable.", "Spur nicht gefunden.", "Pista no encontrada.", "Traccia non trovata.", "Faixa não encontrada."],
    replaced: [
        "{hits} replacement(s) in {lines} line(s) — not saved yet.",
        "{hits} remplacement(s) dans {lines} ligne(s) — pas encore enregistré.",
        "{hits} Ersetzung(en) in {lines} Zeile(n) — noch nicht gespeichert.",
        "{hits} reemplazo(s) en {lines} línea(s) — aún sin guardar.",
        "Sostituzioni: {hits}, righe: {lines} — non ancora salvate.",
        "{hits} substituição(ões) em {lines} linha(s) — ainda não salvas.",
    ],
    marked_deleted: [
        "{n} line(s) marked for deletion: removed from the file when you save.",
        "{n} ligne(s) à supprimer\u{a0}: retirées du fichier à l'enregistrement.",
        "{n} Zeile(n) zum Löschen vorgemerkt: Beim Speichern aus der Datei entfernt.",
        "{n} línea(s) por eliminar: se quitan del archivo al guardar.",
        "Righe da eliminare: {n}. Saranno rimosse dal file al salvataggio.",
        "{n} linha(s) a excluir: removidas do arquivo ao salvar.",
    ],
    undone: ["Undone: {what}.", "Annulé\u{a0}: {what}.", "Rückgängig: {what}.", "Deshecho: {what}.", "Annullato: {what}.", "Desfeito: {what}."],
    redone: ["Redone: {what}.", "Rétabli\u{a0}: {what}.", "Wiederholt: {what}.", "Rehecho: {what}.", "Ripetuto: {what}.", "Refeito: {what}."],
    what_line: ["line {n}", "ligne {n}", "Zeile {n}", "línea {n}", "riga {n}", "linha {n}"],
    what_new: ["a new line", "une nouvelle ligne", "eine neue Zeile", "una línea nueva", "una nuova riga", "uma nova linha"],
    what_lines: ["{n} lines", "{n} lignes", "{n} Zeilen", "{n} líneas", "{n} righe", "{n} linhas"],
    exported: [
        "{n} line(s) exported to {name} (UTF-8).",
        "{n} ligne(s) exportée(s) vers {name} (UTF-8).",
        "{n} Zeile(n) nach {name} exportiert (UTF-8).",
        "{n} línea(s) exportadas a {name} (UTF-8).",
        "Righe esportate in {name}: {n} (UTF-8).",
        "{n} linha(s) exportadas para {name} (UTF-8).",
    ],
    exported_unsaved: [
        "{n} line(s) exported to {name} (UTF-8, unsaved changes included).",
        "{n} ligne(s) exportée(s) vers {name} (UTF-8, modifications non enregistrées comprises).",
        "{n} Zeile(n) nach {name} exportiert (UTF-8, mit ungespeicherten Änderungen).",
        "{n} línea(s) exportadas a {name} (UTF-8, incluidos los cambios sin guardar).",
        "Righe esportate in {name}: {n} (UTF-8, comprese le modifiche non salvate).",
        "{n} linha(s) exportadas para {name} (UTF-8, incluindo as alterações não salvas).",
    ],
    export_failed: [
        "Export failed: {e}",
        "Échec de l'export\u{a0}: {e}",
        "Export fehlgeschlagen: {e}",
        "Error al exportar: {e}",
        "Esportazione non riuscita: {e}",
        "Falha na exportação: {e}",
    ],
    export_damaged: [
        "Exported, but {n} line(s) have bytes that are invalid in {enc} and were replaced by a placeholder. Choose the right encoding and export again.",
        "Exporté, mais {n} ligne(s) contiennent des octets invalides en {enc}, remplacés par un caractère de substitution. Choisissez le bon encodage et exportez à nouveau.",
        "Exportiert, aber {n} Zeile(n) enthalten in {enc} ungültige Bytes, die durch ein Ersatzzeichen ersetzt wurden. Die richtige Kodierung wählen und erneut exportieren.",
        "Exportado, pero {n} línea(s) tienen bytes no válidos en {enc}, sustituidos por un carácter de reemplazo. Elija la codificación correcta y vuelva a exportar.",
        "Esportato, ma le righe con byte non validi in {enc} sono {n}: i byte sono stati sostituiti da un segnaposto. Scegli la codifica corretta ed esporta di nuovo.",
        "Exportado, mas {n} linha(s) têm bytes inválidos em {enc}, substituídos por um caractere de preenchimento. Escolha a codificação correta e exporte novamente.",
    ],
    write_failed: [
        "Write failed: {e}",
        "Échec de l'écriture\u{a0}: {e}",
        "Schreiben fehlgeschlagen: {e}",
        "Error de escritura: {e}",
        "Scrittura non riuscita: {e}",
        "Falha na gravação: {e}",
    ],
    busy_close: [
        "Writing in progress: wait before closing the window.",
        "Écriture en cours\u{a0}: patientez avant de fermer la fenêtre.",
        "Schreibvorgang läuft: Vor dem Schließen des Fensters bitte warten.",
        "Escritura en curso: espere antes de cerrar la ventana.",
        "Scrittura in corso: attendi prima di chiudere la finestra.",
        "Gravação em andamento: aguarde antes de fechar a janela.",
    ],
    new_times: [
        "New line: use h:mm:ss.mmm, with the end after the start.",
        "Nouvelle ligne\u{a0}: format h:mm:ss.mmm, la fin après le début.",
        "Neue Zeile: Format h:mm:ss.mmm, Ende nach Beginn.",
        "Línea nueva: formato h:mm:ss.mmm, con el fin después del inicio.",
        "Nuova riga: formato h:mm:ss.mmm, con la fine dopo l'inizio.",
        "Nova linha: formato h:mm:ss.mmm, com o fim depois do início.",
    ],
    new_without_text: [
        "Type the text of the new line at {time}.",
        "Saisissez le texte de la nouvelle ligne à {time}.",
        "Den Text der neuen Zeile bei {time} eingeben.",
        "Escriba el texto de la línea nueva en {time}.",
        "Scrivi il testo della nuova riga a {time}.",
        "Digite o texto da nova linha em {time}.",
    ],
    unmappable: [
        "Line {n}: '{ch}' cannot be written in {enc}.",
        "Ligne {n}\u{a0}: «\u{a0}{ch}\u{a0}» ne peut pas être écrit en {enc}.",
        "Zeile {n}: '{ch}' kann nicht in {enc} geschrieben werden.",
        "Línea {n}: '{ch}' no se puede escribir en {enc}.",
        "Riga {n}: '{ch}' non può essere scritto in {enc}.",
        "Linha {n}: '{ch}' não pode ser gravado em {enc}.",
    ],
    unmappable_new: [
        "'{ch}' cannot be written in {enc}.",
        "«\u{a0}{ch}\u{a0}» ne peut pas être écrit en {enc}.",
        "'{ch}' kann nicht in {enc} geschrieben werden.",
        "'{ch}' no se puede escribir en {enc}.",
        "'{ch}' non può essere scritto in {enc}.",
        "'{ch}' não pode ser gravado em {enc}.",
    ],
    no_cluster: [
        "This time is too far from the video: no part of the file can hold the line.",
        "Ce temps est trop éloigné de la vidéo\u{a0}: aucune partie du fichier ne peut accueillir la ligne.",
        "Diese Zeit liegt zu weit vom Video entfernt: Kein Teil der Datei kann die Zeile aufnehmen.",
        "Este tiempo está demasiado lejos del vídeo: ninguna parte del archivo puede contener la línea.",
        "Questo tempo è troppo lontano dal video: nessuna parte del file può contenere la riga.",
        "Este tempo está longe demais do vídeo: nenhuma parte do arquivo pode conter a linha.",
    ],
    no_room: [
        "Not enough room: the end of the file has to be shifted (about {size}).",
        "Place insuffisante\u{a0}: la fin du fichier doit être décalée (environ {size}).",
        "Nicht genug Platz: Das Dateiende muss verschoben werden (etwa {size}).",
        "No hay espacio suficiente: hay que desplazar el final del archivo (unos {size}).",
        "Spazio insufficiente: bisogna spostare la fine del file (circa {size}).",
        "Espaço insuficiente: é preciso deslocar o final do arquivo (cerca de {size}).",
    ],
    settings_failed: [
        "The language choice could not be saved: {e}",
        "Le choix de la langue n'a pas pu être enregistré\u{a0}: {e}",
        "Die Sprachwahl konnte nicht gespeichert werden: {e}",
        "No se pudo guardar el idioma elegido: {e}",
        "Impossibile salvare la lingua scelta: {e}",
        "Não foi possível salvar o idioma escolhido: {e}",
    ],
    // Dialogs
    rewrite_title: [
        "Rewrite the end of the file?",
        "Réécrire la fin du fichier\u{a0}?",
        "Dateiende neu schreiben?",
        "¿Reescribir el final del archivo?",
        "Riscrivere la fine del file?",
        "Regravar o final do arquivo?",
    ],
    rewrite_note: [
        "This can take a while on a large file. Do not quit meanwhile.",
        "Cela peut être long sur un gros fichier. Ne quittez pas pendant ce temps.",
        "Bei großen Dateien kann das dauern. Währenddessen nicht beenden.",
        "Puede tardar en un archivo grande. No salga mientras tanto.",
        "Con un file grande può richiedere tempo. Non uscire nel frattempo.",
        "Pode demorar em um arquivo grande. Não saia enquanto isso.",
    ],
    rewrite_and_save: ["Rewrite and save", "Réécrire et enregistrer", "Neu schreiben und speichern", "Reescribir y guardar", "Riscrivi e salva", "Regravar e salvar"],
    cancel: ["Cancel", "Annuler", "Abbrechen", "Cancelar", "Annulla", "Cancelar"],
    quit_title: [
        "Save your changes?",
        "Enregistrer les modifications\u{a0}?",
        "Änderungen speichern?",
        "¿Guardar los cambios?",
        "Salvare le modifiche?",
        "Salvar as alterações?",
    ],
    quit_body: [
        "Not saved yet: {what}.",
        "Pas encore enregistré\u{a0}: {what}.",
        "Noch nicht gespeichert: {what}.",
        "Sin guardar: {what}.",
        "Non ancora salvato: {what}.",
        "Ainda não salvo: {what}.",
    ],
    save_and_quit: ["💾 Save and quit", "💾 Enregistrer et quitter", "💾 Speichern und beenden", "💾 Guardar y salir", "💾 Salva ed esci", "💾 Salvar e sair"],
    quit_anyway: ["Quit without saving", "Quitter sans enregistrer", "Ohne Speichern beenden", "Salir sin guardar", "Esci senza salvare", "Sair sem salvar"],
    writing: ["Writing…", "Écriture…", "Schreiben…", "Escribiendo…", "Scrittura…", "Gravando…"],
    writing_note: [
        "Do not quit the application or open the file in another program.",
        "Ne quittez pas l'application et n'ouvrez pas le fichier dans un autre programme.",
        "Die Anwendung nicht beenden und die Datei nicht in einem anderen Programm öffnen.",
        "No salga de la aplicación ni abra el archivo en otro programa.",
        "Non chiudere l'applicazione e non aprire il file con un altro programma.",
        "Não saia do aplicativo nem abra o arquivo em outro programa.",
    ],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.split('{').skip(1).filter_map(|part| part.split_once('}').map(|p| p.0)).collect()
    }

    #[test]
    fn every_translation_inserts_the_same_values() {
        for (key, texts) in ALL_TEXTS {
            for (lang, text) in Lang::ALL.iter().zip(texts) {
                assert!(!text.is_empty(), "{key} in {lang:?}");
                assert_eq!(placeholders(text), placeholders(texts[0]), "{key} in {lang:?}");
            }
        }
    }

    #[test]
    fn locales_and_sizes() {
        assert_eq!(Lang::from_locale("fr-FR"), Some(Lang::French));
        assert_eq!(Lang::from_locale("pt_BR.UTF-8"), Some(Lang::Portuguese));
        assert_eq!(Lang::from_locale("DE"), Some(Lang::German));
        assert_eq!(Lang::from_locale("ja-JP"), None);
        assert_eq!(Lang::from_locale(""), None);
        assert_eq!(Lang::English.size(2048), "2.0 KB");
        assert_eq!(Lang::French.size(2048), "2,0 Ko");
        assert_eq!(Lang::German.size(2048), "2,0 KB");
    }
}
