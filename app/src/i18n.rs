//! Every text of the interface. Each key lists one translation per language, in the order of
//! `Lang`, so that a missing one does not compile. `{name}` marks a value inserted by `fill`.
//! Details reported by the engine (damaged file, system errors) stay in English.

use std::fmt::Display;

const LANGUAGES: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    English,
    French,
    German,
    Spanish,
    Italian,
    Portuguese,
    /// Simplified characters.
    Chinese,
    Japanese,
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

        #[cfg(test)]
        impl Lang {
            pub fn all_texts(self) -> impl Iterator<Item = &'static str> {
                ALL_TEXTS.iter().map(move |(_, texts)| texts[self as usize])
            }
        }
    };
}

impl Lang {
    pub const ALL: [Lang; LANGUAGES] = [
        Lang::English,
        Lang::French,
        Lang::German,
        Lang::Spanish,
        Lang::Italian,
        Lang::Portuguese,
        Lang::Chinese,
        Lang::Japanese,
    ];

    /// ISO 639-1 code, as saved in the preferences.
    pub fn code(self) -> &'static str {
        ["en", "fr", "de", "es", "it", "pt", "zh", "ja"][self as usize]
    }

    /// The name of the language in that language, for the selector.
    pub fn native_name(self) -> &'static str {
        ["English", "Français", "Deutsch", "Español", "Italiano", "Português", "简体中文", "日本語"][self as usize]
    }

    /// From a locale name such as "fr-FR" or "pt_BR.UTF-8".
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let locale = locale.trim().to_ascii_lowercase();
        let mut parts = locale.split(['-', '_', '.']);
        let primary = parts.next()?;
        // Only simplified characters are translated: readers of traditional ones are not matched.
        let region: Vec<&str> = parts.collect();
        if primary == "zh" && !region.contains(&"hans") && region.iter().any(|p| ["hant", "tw", "hk", "mo"].contains(p)) {
            return None;
        }
        Lang::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// A file size with the unit and decimal mark of the language.
    pub fn size(self, bytes: u64) -> String {
        let size = edit::human_size(bytes);
        match self {
            Lang::English | Lang::Chinese | Lang::Japanese => size,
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
            .join(self.list_separator())
    }
}

// Order: English, French, German, Spanish, Italian, Portuguese (Brazil), Chinese (simplified),
// Japanese.
strings! {
    // Toolbar
    open: ["📂 Open…", "📂 Ouvrir…", "📂 Öffnen…", "📂 Abrir…", "📂 Apri…", "📂 Abrir…", "📂 打开…", "📂 開く…"],
    undo: ["↺ Undo", "↺ Annuler", "↺ Rückgängig", "↺ Deshacer", "↺ Annulla", "↺ Desfazer", "↺ 撤销", "↺ 元に戻す"],
    redo: ["↻ Redo", "↻ Rétablir", "↻ Wiederholen", "↻ Rehacer", "↻ Ripeti", "↻ Refazer", "↻ 重做", "↻ やり直す"],
    either: ["{a} or {b}", "{a} ou {b}", "{a} oder {b}", "{a} o {b}", "{a} o {b}", "{a} ou {b}", "{a} 或 {b}", "{a} または {b}"],
    add_line: ["➕ Add line", "➕ Ajouter une ligne", "➕ Neue Zeile", "➕ Añadir línea", "➕ Aggiungi riga", "➕ Nova linha", "➕ 添加行", "➕ 行を追加"],
    delete_n: ["🗑 Delete ({n})", "🗑 Supprimer ({n})", "🗑 Löschen ({n})", "🗑 Eliminar ({n})", "🗑 Elimina ({n})", "🗑 Excluir ({n})", "🗑 删除 ({n})", "🗑 削除 ({n})"],
    delete_n_hint: [
        "Mark the ticked lines for deletion",
        "Marquer les lignes cochées comme à supprimer",
        "Angehakte Zeilen zum Löschen vormerken",
        "Marcar las líneas seleccionadas para eliminarlas",
        "Segna le righe selezionate da eliminare",
        "Marcar as linhas selecionadas para exclusão",
        "将勾选的行标记为删除",
        "チェックした行を削除対象にします",
    ],
    search: ["🔍 Search", "🔍 Rechercher", "🔍 Suchen", "🔍 Buscar", "🔍 Cerca", "🔍 Buscar", "🔍 搜索", "🔍 検索"],
    export: ["📤 Export…", "📤 Exporter…", "📤 Exportieren…", "📤 Exportar…", "📤 Esporta…", "📤 Exportar…", "📤 导出…", "📤 書き出し…"],
    export_hint: [
        "Save this track as a subtitle file (UTF-8)",
        "Enregistrer cette piste dans un fichier de sous-titres (UTF-8)",
        "Diese Spur als Untertiteldatei speichern (UTF-8)",
        "Guardar esta pista como archivo de subtítulos (UTF-8)",
        "Salva questa traccia come file di sottotitoli (UTF-8)",
        "Salvar esta faixa como arquivo de legendas (UTF-8)",
        "将此轨道保存为字幕文件（UTF-8）",
        "このトラックを字幕ファイルとして保存します（UTF-8）",
    ],
    subtitle_files: ["Subtitles", "Sous-titres", "Untertitel", "Subtítulos", "Sottotitoli", "Legendas", "字幕", "字幕"],
    discard: ["Discard changes", "Tout abandonner", "Verwerfen", "Descartar todo", "Scarta tutto", "Descartar tudo", "放弃更改", "変更を破棄"],
    save: ["💾 Save", "💾 Enregistrer", "💾 Speichern", "💾 Guardar", "💾 Salva", "💾 Salvar", "💾 保存", "💾 保存"],
    encoding: ["Encoding:", "Encodage\u{a0}:", "Kodierung:", "Codificación:", "Codifica:", "Codificação:", "编码：", "文字コード："],
    locked: [
        "Save or discard your changes to switch track or encoding.",
        "Enregistrez ou abandonnez vos modifications pour changer de piste ou d'encodage.",
        "Änderungen speichern oder verwerfen, um Spur oder Kodierung zu wechseln.",
        "Guarde o descarte los cambios para cambiar de pista o de codificación.",
        "Salva o scarta le modifiche per cambiare traccia o codifica.",
        "Salve ou descarte as alterações para trocar de faixa ou codificação.",
        "保存或放弃更改后才能切换轨道或编码。",
        "トラックや文字コードを切り替えるには、変更を保存するか破棄してください。",
    ],
    try_encoding: [
        "⚠ invalid bytes in {enc} — try {hint}",
        "⚠ octets invalides en {enc} — essayer {hint}",
        "⚠ ungültige Bytes in {enc} — {hint} versuchen",
        "⚠ bytes no válidos en {enc} — probar {hint}",
        "⚠ byte non validi in {enc} — prova {hint}",
        "⚠ bytes inválidos em {enc} — tentar {hint}",
        "⚠ {enc} 中有无效字节 — 试试 {hint}",
        "⚠ {enc} では無効なバイトがあります — {hint} を試す",
    ],
    language: ["Language", "Langue", "Sprache", "Idioma", "Lingua", "Idioma", "语言", "言語"],
    // Search bar
    find: ["Find", "Rechercher", "Suchen", "Buscar", "Trova", "Localizar", "查找", "検索する文字列"],
    replace_with: ["Replace with", "Remplacer par", "Ersetzen durch", "Reemplazar por", "Sostituisci con", "Substituir por", "替换为", "置換後の文字列"],
    match_case: [
        "Match case",
        "Respecter la casse",
        "Groß-/Kleinschreibung",
        "Distinguir mayúsculas",
        "Maiuscole/minuscole",
        "Diferenciar maiúsculas",
        "区分大小写",
        "大文字と小文字を区別",
    ],
    only_matching: ["Only matching lines", "Résultats seulement", "Nur Treffer", "Solo coincidencias", "Solo corrispondenze", "Só correspondências", "只显示匹配行", "一致する行のみ"],
    replace_all: ["Replace all", "Tout remplacer", "Alle ersetzen", "Reemplazar todo", "Sostituisci tutto", "Substituir tudo", "全部替换", "すべて置換"],
    close: ["✖ Close", "✖ Fermer", "✖ Schließen", "✖ Cerrar", "✖ Chiudi", "✖ Fechar", "✖ 关闭", "✖ 閉じる"],
    matches: [
        "{hits} match(es) in {lines} line(s)",
        "{hits} résultat(s) dans {lines} ligne(s)",
        "{hits} Treffer in {lines} Zeile(n)",
        "{hits} resultado(s) en {lines} línea(s)",
        "Risultati: {hits}, righe: {lines}",
        "{hits} resultado(s) em {lines} linha(s)",
        "{lines} 行中有 {hits} 处匹配",
        "{lines} 行で {hits} 件一致",
    ],
    // List
    select_all: ["Select all", "Tout sélectionner", "Alle auswählen", "Seleccionar todo", "Seleziona tutto", "Selecionar tudo", "全选", "すべて選択"],
    col_time: ["Time", "Temps", "Zeit", "Tiempo", "Tempo", "Tempo", "时间", "時間"],
    col_text: ["Text", "Texte", "Text", "Texto", "Testo", "Texto", "文本", "テキスト"],
    col_status: ["Status", "État", "Status", "Estado", "Stato", "Estado", "状态", "状態"],
    line_count: ["{n} line(s)", "{n} ligne(s)", "{n} Zeile(n)", "{n} línea(s)", "Righe: {n}", "{n} linha(s)", "{n} 行", "{n} 行"],
    shown_of: [
        "{shown} of {total} line(s) shown",
        "{shown} ligne(s) affichée(s) sur {total}",
        "{shown} von {total} Zeile(n) angezeigt",
        "{shown} de {total} línea(s) visibles",
        "Righe visibili: {shown} di {total}",
        "{shown} de {total} linha(s) exibidas",
        "显示 {shown} / {total} 行",
        "{total} 行中 {shown} 行を表示",
    ],
    hidden_ticked: [
        "{n} ticked line(s) hidden by the filter",
        "{n} ligne(s) cochée(s) masquée(s) par le filtre",
        "{n} angehakte Zeile(n) durch den Filter verborgen",
        "{n} línea(s) seleccionada(s) oculta(s) por el filtro",
        "Righe selezionate nascoste dal filtro: {n}",
        "{n} linha(s) selecionada(s) oculta(s) pelo filtro",
        "{n} 个勾选的行被筛选隐藏",
        "チェックした {n} 行がフィルターで非表示です",
    ],
    shift_hint: [
        "Shift+click ticks a range",
        "Maj+clic coche une plage",
        "Umschalt+Klick hakt einen Bereich an",
        "Mayús+clic selecciona un intervalo",
        "Maiusc+clic seleziona un intervallo",
        "Shift+clique seleciona um intervalo",
        "按住 Shift 点击可勾选一段",
        "Shift+クリックで範囲をチェック",
    ],
    select_line: ["Select line {n}", "Sélectionner la ligne {n}", "Zeile {n} auswählen", "Seleccionar la línea {n}", "Seleziona la riga {n}", "Selecionar a linha {n}", "选择第 {n} 行", "{n} 行目を選択"],
    delete_line: ["Delete line {n}", "Supprimer la ligne {n}", "Zeile {n} löschen", "Eliminar la línea {n}", "Elimina la riga {n}", "Excluir a linha {n}", "删除第 {n} 行", "{n} 行目を削除"],
    restore_line: ["Restore line {n}", "Restaurer la ligne {n}", "Zeile {n} wiederherstellen", "Restaurar la línea {n}", "Ripristina la riga {n}", "Restaurar a linha {n}", "恢复第 {n} 行", "{n} 行目を復元"],
    add_after: [
        "Add a line after line {n}",
        "Ajouter une ligne après la ligne {n}",
        "Neue Zeile nach Zeile {n}",
        "Añadir una línea después de la línea {n}",
        "Aggiungi una riga dopo la riga {n}",
        "Adicionar uma linha depois da linha {n}",
        "在第 {n} 行后添加一行",
        "{n} 行目の後に行を追加",
    ],
    add_after_new: [
        "Add a line after this new line",
        "Ajouter une ligne après cette nouvelle ligne",
        "Neue Zeile nach dieser neuen Zeile",
        "Añadir una línea después de esta línea nueva",
        "Aggiungi una riga dopo questa nuova riga",
        "Adicionar uma linha depois desta nova linha",
        "在此新行后添加一行",
        "この新しい行の後に行を追加",
    ],
    remove_new: ["Remove new line", "Retirer la nouvelle ligne", "Neue Zeile entfernen", "Quitar la línea nueva", "Rimuovi la nuova riga", "Remover a nova linha", "移除新行", "新しい行を取り消す"],
    start_new: ["Start of new line", "Début de la nouvelle ligne", "Beginn der neuen Zeile", "Inicio de la línea nueva", "Inizio della nuova riga", "Início da nova linha", "新行的开始时间", "新しい行の開始時間"],
    end_new: ["End of new line", "Fin de la nouvelle ligne", "Ende der neuen Zeile", "Fin de la línea nueva", "Fine della nuova riga", "Fim da nova linha", "新行的结束时间", "新しい行の終了時間"],
    text_new: ["Text of new line", "Texte de la nouvelle ligne", "Text der neuen Zeile", "Texto de la línea nueva", "Testo della nuova riga", "Texto da nova linha", "新行的文本", "新しい行のテキスト"],
    text_hint: ["Subtitle text", "Texte du sous-titre", "Untertiteltext", "Texto del subtítulo", "Testo del sottotitolo", "Texto da legenda", "字幕文本", "字幕テキスト"],
    status_edited: ["• Edited", "• Modifiée", "• Geändert", "• Modificada", "• Modificata", "• Modificada", "• 已修改", "• 編集済み"],
    status_new: ["+ New", "+ Nouvelle", "+ Neu", "+ Nueva", "+ Nuova", "+ Nova", "+ 新增", "+ 新規"],
    status_deleted: ["× Deleted", "× Supprimée", "× Gelöscht", "× Eliminada", "× Eliminata", "× Excluída", "× 已删除", "× 削除"],
    status_longer: ["⚠ Longer", "⚠ Plus longue", "⚠ Länger", "⚠ Más larga", "⚠ Più lunga", "⚠ Mais longa", "⚠ 超长", "⚠ 長さ超過"],
    status_not_in: [
        "⚠ '{ch}' not in {enc}",
        "⚠ '{ch}' absent de {enc}",
        "⚠ '{ch}' nicht in {enc}",
        "⚠ '{ch}' no está en {enc}",
        "⚠ '{ch}' assente in {enc}",
        "⚠ '{ch}' ausente em {enc}",
        "⚠ {enc} 无法表示“{ch}”",
        "⚠ 「{ch}」は {enc} にありません",
    ],
    status_bad_bytes: ["⚠ Invalid bytes", "⚠ Octets invalides", "⚠ Ungültige Bytes", "⚠ Bytes no válidos", "⚠ Byte non validi", "⚠ Bytes inválidos", "⚠ 无效字节", "⚠ 無効なバイト"],
    status_times: ["⚠ Check times", "⚠ Temps à revoir", "⚠ Zeiten prüfen", "⚠ Revisar tiempos", "⚠ Controlla tempi", "⚠ Ver tempos", "⚠ 检查时间", "⚠ 時間を確認"],
    tip_in_place: [
        "{len} of {cap} bytes: written in place.",
        "{len} octets sur {cap}\u{a0}: écrit sur place.",
        "{len} von {cap} Bytes: wird an Ort und Stelle geschrieben.",
        "{len} de {cap} bytes: se escribe en el mismo sitio.",
        "{len} di {cap} byte: scrittura sul posto.",
        "{len} de {cap} bytes: gravado no mesmo lugar.",
        "{len}/{cap} 字节：原位写入。",
        "{len}/{cap} バイト：その場で書き込みます。",
    ],
    tip_longer: [
        "{len} bytes for {cap} available: the end of the file will be shifted.",
        "{len} octets pour {cap} disponibles\u{a0}: la fin du fichier sera décalée.",
        "{len} Bytes bei {cap} verfügbaren: Das Dateiende wird verschoben.",
        "{len} bytes para {cap} disponibles: se desplazará el final del archivo.",
        "{len} byte per {cap} disponibili: la fine del file sarà spostata.",
        "{len} bytes para {cap} disponíveis: o final do arquivo será deslocado.",
        "需要 {len} 字节，只有 {cap} 字节可用：文件末尾将被移动。",
        "{len} バイト必要ですが、使えるのは {cap} バイトです。ファイルの末尾がずれます。",
    ],
    tip_bad_bytes: [
        "Pick the right encoding to read this line.",
        "Choisissez le bon encodage pour lire cette ligne.",
        "Die richtige Kodierung wählen, um diese Zeile zu lesen.",
        "Elija la codificación correcta para leer esta línea.",
        "Scegli la codifica corretta per leggere questa riga.",
        "Escolha a codificação correta para ler esta linha.",
        "请选择正确的编码以读取此行。",
        "この行を読むには正しい文字コードを選んでください。",
    ],
    tip_times: [
        "Use h:mm:ss.mmm, with the end after the start.",
        "Format h:mm:ss.mmm, la fin après le début.",
        "Format h:mm:ss.mmm, Ende nach Beginn.",
        "Formato h:mm:ss.mmm, con el fin después del inicio.",
        "Formato h:mm:ss.mmm, con la fine dopo l'inizio.",
        "Formato h:mm:ss.mmm, com o fim depois do início.",
        "请使用 h:mm:ss.mmm 格式，结束时间须晚于开始时间。",
        "h:mm:ss.mmm の形式で、終了は開始より後にしてください。",
    ],
    // Empty window
    empty_title: [
        "Drop an .mkv file here",
        "Déposez un fichier .mkv ici",
        ".mkv-Datei hier ablegen",
        "Suelte aquí un archivo .mkv",
        "Trascina qui un file .mkv",
        "Solte um arquivo .mkv aqui",
        "将 .mkv 文件拖到此处",
        ".mkv ファイルをここにドロップ",
    ],
    empty_hint: [
        "to edit its text subtitles (SRT, ASS, WebVTT)",
        "pour modifier ses sous-titres texte (SRT, ASS, WebVTT)",
        "um die Textuntertitel zu bearbeiten (SRT, ASS, WebVTT)",
        "para editar sus subtítulos de texto (SRT, ASS, WebVTT)",
        "per modificarne i sottotitoli testuali (SRT, ASS, WebVTT)",
        "para editar as legendas de texto (SRT, ASS, WebVTT)",
        "编辑其中的文本字幕（SRT、ASS、WebVTT）",
        "テキスト字幕（SRT・ASS・WebVTT）を編集できます",
    ],
    open_file: ["Open a file…", "Ouvrir un fichier…", "Datei öffnen…", "Abrir un archivo…", "Apri un file…", "Abrir um arquivo…", "打开文件…", "ファイルを開く…"],
    empty_note: [
        "Changes are written straight into the file: the video is never re-encoded.",
        "Les modifications sont écrites directement dans le fichier\u{a0}: la vidéo n'est jamais réencodée.",
        "Änderungen werden direkt in die Datei geschrieben: Das Video wird nie neu kodiert.",
        "Los cambios se escriben directamente en el archivo: el vídeo nunca se recodifica.",
        "Le modifiche vengono scritte direttamente nel file: il video non viene mai ricodificato.",
        "As alterações são gravadas direto no arquivo: o vídeo nunca é recodificado.",
        "更改直接写入文件：视频绝不会重新编码。",
        "変更はファイルに直接書き込まれます。映像が再エンコードされることはありません。",
    ],
    // Status bar and messages
    idle_hint: [
        "Changes stay here until you save them.",
        "Les modifications restent ici jusqu'à l'enregistrement.",
        "Änderungen bleiben hier, bis Sie speichern.",
        "Los cambios se quedan aquí hasta que los guarde.",
        "Le modifiche restano qui finché non le salvi.",
        "As alterações ficam aqui até você salvar.",
        "更改在保存前只保留在这里。",
        "変更は保存するまでここに保持されます。",
    ],
    pending: [
        "To save: {what}. {effect}",
        "À enregistrer\u{a0}: {what}. {effect}",
        "Zu speichern: {what}. {effect}",
        "Por guardar: {what}. {effect}",
        "Da salvare: {what}. {effect}",
        "A salvar: {what}. {effect}",
        "待保存：{what}。{effect}",
        "未保存：{what}。{effect}",
    ],
    n_edited: ["{n} edited", "{n} modifiée(s)", "{n} geändert", "{n} modificada(s)", "modificate: {n}", "{n} modificada(s)", "修改 {n} 行", "編集 {n} 行"],
    n_added: ["{n} added", "{n} ajoutée(s)", "{n} neu", "{n} añadida(s)", "aggiunte: {n}", "{n} adicionada(s)", "新增 {n} 行", "追加 {n} 行"],
    n_deleted: ["{n} deleted", "{n} supprimée(s)", "{n} gelöscht", "{n} eliminada(s)", "eliminate: {n}", "{n} excluída(s)", "删除 {n} 行", "削除 {n} 行"],
    list_separator: [", ", ", ", ", ", ", ", ", ", ", ", "，", "、"],
    effect_none: ["Nothing to write.", "Rien à écrire.", "Nichts zu schreiben.", "Nada que escribir.", "Niente da scrivere.", "Nada a gravar.", "没有需要写入的内容。", "書き込む内容はありません。"],
    effect_in_place: [
        "Written in place ({bytes}): the file size does not change.",
        "Écriture sur place ({bytes})\u{a0}: la taille du fichier ne change pas.",
        "Schreiben an Ort und Stelle ({bytes}): Die Dateigröße bleibt gleich.",
        "Escritura en el mismo sitio ({bytes}): el tamaño del archivo no cambia.",
        "Scrittura sul posto ({bytes}): la dimensione del file non cambia.",
        "Gravação no mesmo lugar ({bytes}): o tamanho do arquivo não muda.",
        "原位写入（{bytes}）：文件大小不变。",
        "その場で書き込みます（{bytes}）。ファイルサイズは変わりません。",
    ],
    effect_rewrite: [
        "The end of the file will be shifted: {size} rewritten, using as much temporary disk space; the file goes from {from} to {to}.",
        "La fin du fichier sera décalée\u{a0}: {size} à réécrire, avec autant d'espace disque temporaire\u{a0}; le fichier passe de {from} à {to}.",
        "Das Dateiende wird verschoben: {size} werden neu geschrieben, mit ebenso viel temporärem Speicherplatz; die Dateigröße ändert sich von {from} auf {to}.",
        "Se desplazará el final del archivo: {size} por reescribir, con el mismo espacio temporal en disco; el archivo pasa de {from} a {to}.",
        "La fine del file sarà spostata: {size} da riscrivere, con altrettanto spazio temporaneo su disco; il file passa da {from} a {to}.",
        "O final do arquivo será deslocado: {size} a regravar, usando o mesmo espaço temporário em disco; o arquivo passa de {from} para {to}.",
        "文件末尾将被移动：需重写 {size}，并占用同样大小的临时磁盘空间；文件大小从 {from} 变为 {to}。",
        "ファイルの末尾がずれます。{size} を書き直し、同じ容量の一時ディスク領域を使います。ファイルサイズは {from} から {to} になります。",
    ],
    saved_in_place: [
        "Saved: {what}. {changed} of {total} bytes changed, file size unchanged.",
        "Enregistré\u{a0}: {what}. {changed} octets modifiés sur {total}, taille du fichier inchangée.",
        "Gespeichert: {what}. {changed} von {total} Bytes geändert, Dateigröße unverändert.",
        "Guardado: {what}. {changed} de {total} bytes cambiados, tamaño del archivo sin cambios.",
        "Salvato: {what}. {changed} di {total} byte modificati, dimensione del file invariata.",
        "Salvo: {what}. {changed} de {total} bytes alterados, tamanho do arquivo inalterado.",
        "已保存：{what}。{total} 字节中更改了 {changed} 字节，文件大小不变。",
        "保存しました：{what}。{total} バイト中 {changed} バイトを変更し、ファイルサイズは変わりません。",
    ],
    saved_rewrite: [
        "Saved: {what}. End of the file shifted ({size} rewritten; {from} to {to}).",
        "Enregistré\u{a0}: {what}. Fin du fichier décalée ({size} réécrits\u{a0}; de {from} à {to}).",
        "Gespeichert: {what}. Dateiende verschoben ({size} neu geschrieben; von {from} auf {to}).",
        "Guardado: {what}. Final del archivo desplazado ({size} reescritos; de {from} a {to}).",
        "Salvato: {what}. Fine del file spostata ({size} riscritti; da {from} a {to}).",
        "Salvo: {what}. Final do arquivo deslocado ({size} regravados; de {from} para {to}).",
        "已保存：{what}。文件末尾已移动（重写 {size}；{from} 变为 {to}）。",
        "保存しました：{what}。ファイルの末尾をずらしました（{size} を書き直し、{from} から {to}）。",
    ],
    saved_nothing: ["Nothing to save.", "Rien à enregistrer.", "Nichts zu speichern.", "Nada que guardar.", "Niente da salvare.", "Nada a salvar.", "没有需要保存的内容。", "保存する内容はありません。"],
    unsaved_open: [
        "There are unsaved changes: save or discard them before opening another file.",
        "Des modifications ne sont pas enregistrées\u{a0}: enregistrez-les ou abandonnez-les avant d'ouvrir un autre fichier.",
        "Es gibt ungespeicherte Änderungen: Vor dem Öffnen einer anderen Datei speichern oder verwerfen.",
        "Hay cambios sin guardar: guárdelos o descártelos antes de abrir otro archivo.",
        "Ci sono modifiche non salvate: salvale o scartale prima di aprire un altro file.",
        "Há alterações não salvas: salve-as ou descarte-as antes de abrir outro arquivo.",
        "有未保存的更改：请先保存或放弃，再打开其他文件。",
        "未保存の変更があります。別のファイルを開く前に保存するか破棄してください。",
    ],
    not_mkv: [
        "'{path}' is not an .mkv file: only .mkv files are accepted.",
        "«\u{a0}{path}\u{a0}» n'est pas un fichier .mkv\u{a0}: seuls les fichiers .mkv sont acceptés.",
        "'{path}' ist keine .mkv-Datei: Nur .mkv-Dateien werden akzeptiert.",
        "'{path}' no es un archivo .mkv: solo se admiten archivos .mkv.",
        "'{path}' non è un file .mkv: sono accettati solo file .mkv.",
        "'{path}' não é um arquivo .mkv: somente arquivos .mkv são aceitos.",
        "“{path}”不是 .mkv 文件：只接受 .mkv 文件。",
        "「{path}」は .mkv ファイルではありません。開けるのは .mkv ファイルのみです。",
    ],
    rolled_back: [
        "An interrupted write was rolled back (file restored).",
        "Une écriture interrompue a été annulée (fichier restauré).",
        "Ein unterbrochener Schreibvorgang wurde rückgängig gemacht (Datei wiederhergestellt).",
        "Se ha revertido una escritura interrumpida (archivo restaurado).",
        "Una scrittura interrotta è stata annullata (file ripristinato).",
        "Uma gravação interrompida foi revertida (arquivo restaurado).",
        "一次中断的写入已回滚（文件已恢复）。",
        "中断した書き込みを取り消しました（ファイルは復元されました）。",
    ],
    completed: [
        "An interrupted write was completed automatically.",
        "Une écriture interrompue a été terminée automatiquement.",
        "Ein unterbrochener Schreibvorgang wurde automatisch abgeschlossen.",
        "Se ha completado automáticamente una escritura interrumpida.",
        "Una scrittura interrotta è stata completata automaticamente.",
        "Uma gravação interrompida foi concluída automaticamente.",
        "一次中断的写入已自动完成。",
        "中断した書き込みを自動的に完了しました。",
    ],
    journal_failed: [
        "Could not recover from the journal: {e}",
        "Reprise depuis le journal impossible\u{a0}: {e}",
        "Wiederherstellung aus dem Journal fehlgeschlagen: {e}",
        "No se pudo recuperar desde el diario: {e}",
        "Impossibile ripristinare dal journal: {e}",
        "Não foi possível recuperar pelo diário: {e}",
        "无法根据日志恢复：{e}",
        "ジャーナルから復旧できませんでした：{e}",
    ],
    rejected: ["File rejected: {e}", "Fichier refusé\u{a0}: {e}", "Datei abgelehnt: {e}", "Archivo rechazado: {e}", "File rifiutato: {e}", "Arquivo recusado: {e}", "文件被拒绝：{e}", "ファイルを開けません：{e}"],
    only_encoded_tracks: [
        "The text subtitle tracks of this file are compressed or encrypted, which is not supported.",
        "Les pistes de sous-titres texte de ce fichier sont compressées ou chiffrées, ce qui n'est pas pris en charge.",
        "Die Textuntertitelspuren dieser Datei sind komprimiert oder verschlüsselt, was nicht unterstützt wird.",
        "Las pistas de subtítulos de texto de este archivo están comprimidas o cifradas, y eso no se admite.",
        "Le tracce di sottotitoli testuali di questo file sono compresse o cifrate: non sono supportate.",
        "As faixas de legendas de texto deste arquivo estão compactadas ou criptografadas, o que não é suportado.",
        "此文件的文本字幕轨道经过压缩或加密，暂不支持。",
        "このファイルのテキスト字幕トラックは圧縮または暗号化されているため、対応していません。",
    ],
    no_text_track: [
        "This file has no text subtitle track (SRT/ASS/WebVTT).",
        "Ce fichier n'a aucune piste de sous-titres texte (SRT/ASS/WebVTT).",
        "Diese Datei hat keine Textuntertitelspur (SRT/ASS/WebVTT).",
        "Este archivo no tiene ninguna pista de subtítulos de texto (SRT/ASS/WebVTT).",
        "Questo file non ha tracce di sottotitoli testuali (SRT/ASS/WebVTT).",
        "Este arquivo não tem nenhuma faixa de legendas de texto (SRT/ASS/WebVTT).",
        "此文件没有文本字幕轨道（SRT/ASS/WebVTT）。",
        "このファイルにはテキスト字幕トラック（SRT/ASS/WebVTT）がありません。",
    ],
    skipped_tracks: [
        "{n} compressed or encrypted subtitle track(s) are not shown: editing them is not supported.",
        "{n} piste(s) de sous-titres compressée(s) ou chiffrée(s) non affichée(s)\u{a0}: leur modification n'est pas prise en charge.",
        "{n} komprimierte oder verschlüsselte Untertitelspur(en) ausgeblendet: Bearbeiten wird nicht unterstützt.",
        "No se muestran {n} pista(s) de subtítulos comprimidas o cifradas: no se pueden editar.",
        "Tracce di sottotitoli compresse o cifrate non mostrate: {n}. La loro modifica non è supportata.",
        "{n} faixa(s) de legendas compactadas ou criptografadas não são exibidas: não é possível editá-las.",
        "有 {n} 个压缩或加密的字幕轨道未显示：暂不支持编辑。",
        "圧縮または暗号化された字幕トラック {n} 個は表示していません（編集には対応していません）。",
    ],
    detected: [
        "Encoding detected: {enc}. If the text looks wrong, pick another one in the list.",
        "Encodage détecté\u{a0}: {enc}. Si le texte paraît incorrect, choisissez-en un autre dans la liste.",
        "Erkannte Kodierung: {enc}. Falls der Text falsch aussieht, eine andere aus der Liste wählen.",
        "Codificación detectada: {enc}. Si el texto se ve mal, elija otra en la lista.",
        "Codifica rilevata: {enc}. Se il testo sembra errato, scegline un'altra dall'elenco.",
        "Codificação detectada: {enc}. Se o texto parecer errado, escolha outra na lista.",
        "检测到的编码：{enc}。如果文字显示不正确，请在列表中选择其他编码。",
        "文字コードを {enc} と判定しました。文字が正しくない場合は、一覧から別のものを選んでください。",
    ],
    read_failed: [
        "Could not read the subtitles: {e}",
        "Lecture des sous-titres impossible\u{a0}: {e}",
        "Untertitel konnten nicht gelesen werden: {e}",
        "No se pudieron leer los subtítulos: {e}",
        "Impossibile leggere i sottotitoli: {e}",
        "Não foi possível ler as legendas: {e}",
        "无法读取字幕：{e}",
        "字幕を読み込めませんでした：{e}",
    ],
    track_missing: ["Track not found.", "Piste introuvable.", "Spur nicht gefunden.", "Pista no encontrada.", "Traccia non trovata.", "Faixa não encontrada.", "找不到该轨道。", "トラックが見つかりません。"],
    replaced: [
        "{hits} replacement(s) in {lines} line(s) — not saved yet.",
        "{hits} remplacement(s) dans {lines} ligne(s) — pas encore enregistré.",
        "{hits} Ersetzung(en) in {lines} Zeile(n) — noch nicht gespeichert.",
        "{hits} reemplazo(s) en {lines} línea(s) — aún sin guardar.",
        "Sostituzioni: {hits}, righe: {lines} — non ancora salvate.",
        "{hits} substituição(ões) em {lines} linha(s) — ainda não salvas.",
        "在 {lines} 行中替换了 {hits} 处 — 尚未保存。",
        "{lines} 行で {hits} 件を置換しました — まだ保存されていません。",
    ],
    marked_deleted: [
        "{n} line(s) marked for deletion: removed from the file when you save.",
        "{n} ligne(s) à supprimer\u{a0}: retirées du fichier à l'enregistrement.",
        "{n} Zeile(n) zum Löschen vorgemerkt: Beim Speichern aus der Datei entfernt.",
        "{n} línea(s) por eliminar: se quitan del archivo al guardar.",
        "Righe da eliminare: {n}. Saranno rimosse dal file al salvataggio.",
        "{n} linha(s) a excluir: removidas do arquivo ao salvar.",
        "已将 {n} 行标记为删除：保存时从文件中移除。",
        "{n} 行を削除対象にしました。保存するとファイルから削除されます。",
    ],
    undone: ["Undone: {what}.", "Annulé\u{a0}: {what}.", "Rückgängig: {what}.", "Deshecho: {what}.", "Annullato: {what}.", "Desfeito: {what}.", "已撤销：{what}。", "元に戻しました：{what}。"],
    redone: ["Redone: {what}.", "Rétabli\u{a0}: {what}.", "Wiederholt: {what}.", "Rehecho: {what}.", "Ripetuto: {what}.", "Refeito: {what}.", "已重做：{what}。", "やり直しました：{what}。"],
    what_line: ["line {n}", "ligne {n}", "Zeile {n}", "línea {n}", "riga {n}", "linha {n}", "第 {n} 行", "{n} 行目"],
    what_new: ["a new line", "une nouvelle ligne", "eine neue Zeile", "una línea nueva", "una nuova riga", "uma nova linha", "一个新行", "新しい行"],
    what_lines: ["{n} lines", "{n} lignes", "{n} Zeilen", "{n} líneas", "{n} righe", "{n} linhas", "{n} 行", "{n} 行"],
    exported: [
        "{n} line(s) exported to {name} (UTF-8).",
        "{n} ligne(s) exportée(s) vers {name} (UTF-8).",
        "{n} Zeile(n) nach {name} exportiert (UTF-8).",
        "{n} línea(s) exportadas a {name} (UTF-8).",
        "Righe esportate in {name}: {n} (UTF-8).",
        "{n} linha(s) exportadas para {name} (UTF-8).",
        "已将 {n} 行导出到 {name}（UTF-8）。",
        "{n} 行を {name} に書き出しました（UTF-8）。",
    ],
    exported_unsaved: [
        "{n} line(s) exported to {name} (UTF-8, unsaved changes included).",
        "{n} ligne(s) exportée(s) vers {name} (UTF-8, modifications non enregistrées comprises).",
        "{n} Zeile(n) nach {name} exportiert (UTF-8, mit ungespeicherten Änderungen).",
        "{n} línea(s) exportadas a {name} (UTF-8, incluidos los cambios sin guardar).",
        "Righe esportate in {name}: {n} (UTF-8, comprese le modifiche non salvate).",
        "{n} linha(s) exportadas para {name} (UTF-8, incluindo as alterações não salvas).",
        "已将 {n} 行导出到 {name}（UTF-8，包含未保存的更改）。",
        "{n} 行を {name} に書き出しました（UTF-8、未保存の変更を含む）。",
    ],
    export_failed: [
        "Export failed: {e}",
        "Échec de l'export\u{a0}: {e}",
        "Export fehlgeschlagen: {e}",
        "Error al exportar: {e}",
        "Esportazione non riuscita: {e}",
        "Falha na exportação: {e}",
        "导出失败：{e}",
        "書き出しに失敗しました：{e}",
    ],
    export_damaged: [
        "Exported, but {n} line(s) have bytes that are invalid in {enc} and were replaced by a placeholder. Choose the right encoding and export again.",
        "Exporté, mais {n} ligne(s) contiennent des octets invalides en {enc}, remplacés par un caractère de substitution. Choisissez le bon encodage et exportez à nouveau.",
        "Exportiert, aber {n} Zeile(n) enthalten in {enc} ungültige Bytes, die durch ein Ersatzzeichen ersetzt wurden. Die richtige Kodierung wählen und erneut exportieren.",
        "Exportado, pero {n} línea(s) tienen bytes no válidos en {enc}, sustituidos por un carácter de reemplazo. Elija la codificación correcta y vuelva a exportar.",
        "Esportato, ma le righe con byte non validi in {enc} sono {n}: i byte sono stati sostituiti da un segnaposto. Scegli la codifica corretta ed esporta di nuovo.",
        "Exportado, mas {n} linha(s) têm bytes inválidos em {enc}, substituídos por um caractere de preenchimento. Escolha a codificação correta e exporte novamente.",
        "已导出，但有 {n} 行包含在 {enc} 中无效的字节，已用占位符替换。请选择正确的编码后重新导出。",
        "書き出しましたが、{n} 行に {enc} では無効なバイトがあり、代替文字に置き換えました。正しい文字コードを選んで、もう一度書き出してください。",
    ],
    write_failed: [
        "Write failed: {e}",
        "Échec de l'écriture\u{a0}: {e}",
        "Schreiben fehlgeschlagen: {e}",
        "Error de escritura: {e}",
        "Scrittura non riuscita: {e}",
        "Falha na gravação: {e}",
        "写入失败：{e}",
        "書き込みに失敗しました：{e}",
    ],
    busy_close: [
        "Writing in progress: wait before closing the window.",
        "Écriture en cours\u{a0}: patientez avant de fermer la fenêtre.",
        "Schreibvorgang läuft: Vor dem Schließen des Fensters bitte warten.",
        "Escritura en curso: espere antes de cerrar la ventana.",
        "Scrittura in corso: attendi prima di chiudere la finestra.",
        "Gravação em andamento: aguarde antes de fechar a janela.",
        "正在写入：请稍候再关闭窗口。",
        "書き込み中です。ウィンドウを閉じるのはお待ちください。",
    ],
    new_times: [
        "New line: use h:mm:ss.mmm, with the end after the start.",
        "Nouvelle ligne\u{a0}: format h:mm:ss.mmm, la fin après le début.",
        "Neue Zeile: Format h:mm:ss.mmm, Ende nach Beginn.",
        "Línea nueva: formato h:mm:ss.mmm, con el fin después del inicio.",
        "Nuova riga: formato h:mm:ss.mmm, con la fine dopo l'inizio.",
        "Nova linha: formato h:mm:ss.mmm, com o fim depois do início.",
        "新行：请使用 h:mm:ss.mmm 格式，结束时间须晚于开始时间。",
        "新しい行：h:mm:ss.mmm の形式で、終了は開始より後にしてください。",
    ],
    new_without_text: [
        "Type the text of the new line at {time}.",
        "Saisissez le texte de la nouvelle ligne à {time}.",
        "Den Text der neuen Zeile bei {time} eingeben.",
        "Escriba el texto de la línea nueva en {time}.",
        "Scrivi il testo della nuova riga a {time}.",
        "Digite o texto da nova linha em {time}.",
        "请输入 {time} 处新行的文本。",
        "{time} の新しい行のテキストを入力してください。",
    ],
    unmappable: [
        "Line {n}: '{ch}' cannot be written in {enc}.",
        "Ligne {n}\u{a0}: «\u{a0}{ch}\u{a0}» ne peut pas être écrit en {enc}.",
        "Zeile {n}: '{ch}' kann nicht in {enc} geschrieben werden.",
        "Línea {n}: '{ch}' no se puede escribir en {enc}.",
        "Riga {n}: '{ch}' non può essere scritto in {enc}.",
        "Linha {n}: '{ch}' não pode ser gravado em {enc}.",
        "第 {n} 行：{enc} 无法写入“{ch}”。",
        "{n} 行目：「{ch}」は {enc} で書き込めません。",
    ],
    unmappable_new: [
        "'{ch}' cannot be written in {enc}.",
        "«\u{a0}{ch}\u{a0}» ne peut pas être écrit en {enc}.",
        "'{ch}' kann nicht in {enc} geschrieben werden.",
        "'{ch}' no se puede escribir en {enc}.",
        "'{ch}' non può essere scritto in {enc}.",
        "'{ch}' não pode ser gravado em {enc}.",
        "{enc} 无法写入“{ch}”。",
        "「{ch}」は {enc} で書き込めません。",
    ],
    no_cluster: [
        "This time is too far from the video: no part of the file can hold the line.",
        "Ce temps est trop éloigné de la vidéo\u{a0}: aucune partie du fichier ne peut accueillir la ligne.",
        "Diese Zeit liegt zu weit vom Video entfernt: Kein Teil der Datei kann die Zeile aufnehmen.",
        "Este tiempo está demasiado lejos del vídeo: ninguna parte del archivo puede contener la línea.",
        "Questo tempo è troppo lontano dal video: nessuna parte del file può contenere la riga.",
        "Este tempo está longe demais do vídeo: nenhuma parte do arquivo pode conter a linha.",
        "该时间距视频太远：文件中没有位置可以容纳这一行。",
        "この時間は映像から離れすぎているため、ファイル内に行を格納できる場所がありません。",
    ],
    no_room: [
        "Not enough room: the end of the file has to be shifted (about {size}).",
        "Place insuffisante\u{a0}: la fin du fichier doit être décalée (environ {size}).",
        "Nicht genug Platz: Das Dateiende muss verschoben werden (etwa {size}).",
        "No hay espacio suficiente: hay que desplazar el final del archivo (unos {size}).",
        "Spazio insufficiente: bisogna spostare la fine del file (circa {size}).",
        "Espaço insuficiente: é preciso deslocar o final do arquivo (cerca de {size}).",
        "空间不足：需要移动文件末尾（约 {size}）。",
        "空き領域が足りません。ファイルの末尾をずらす必要があります（約 {size}）。",
    ],
    settings_failed: [
        "The language choice could not be saved: {e}",
        "Le choix de la langue n'a pas pu être enregistré\u{a0}: {e}",
        "Die Sprachwahl konnte nicht gespeichert werden: {e}",
        "No se pudo guardar el idioma elegido: {e}",
        "Impossibile salvare la lingua scelta: {e}",
        "Não foi possível salvar o idioma escolhido: {e}",
        "无法保存语言选择：{e}",
        "言語の設定を保存できませんでした：{e}",
    ],
    // Dialogs
    rewrite_title: [
        "Rewrite the end of the file?",
        "Réécrire la fin du fichier\u{a0}?",
        "Dateiende neu schreiben?",
        "¿Reescribir el final del archivo?",
        "Riscrivere la fine del file?",
        "Regravar o final do arquivo?",
        "要重写文件末尾吗？",
        "ファイルの末尾を書き直しますか？",
    ],
    rewrite_note: [
        "This can take a while on a large file. Do not quit meanwhile.",
        "Cela peut être long sur un gros fichier. Ne quittez pas pendant ce temps.",
        "Bei großen Dateien kann das dauern. Währenddessen nicht beenden.",
        "Puede tardar en un archivo grande. No salga mientras tanto.",
        "Con un file grande può richiedere tempo. Non uscire nel frattempo.",
        "Pode demorar em um arquivo grande. Não saia enquanto isso.",
        "大文件可能需要一些时间。期间请勿退出。",
        "大きなファイルでは時間がかかることがあります。その間は終了しないでください。",
    ],
    rewrite_and_save: ["Rewrite and save", "Réécrire et enregistrer", "Neu schreiben und speichern", "Reescribir y guardar", "Riscrivi e salva", "Regravar e salvar", "重写并保存", "書き直して保存"],
    cancel: ["Cancel", "Annuler", "Abbrechen", "Cancelar", "Annulla", "Cancelar", "取消", "キャンセル"],
    quit_title: [
        "Save your changes?",
        "Enregistrer les modifications\u{a0}?",
        "Änderungen speichern?",
        "¿Guardar los cambios?",
        "Salvare le modifiche?",
        "Salvar as alterações?",
        "要保存更改吗？",
        "変更を保存しますか？",
    ],
    quit_body: [
        "Not saved yet: {what}.",
        "Pas encore enregistré\u{a0}: {what}.",
        "Noch nicht gespeichert: {what}.",
        "Sin guardar: {what}.",
        "Non ancora salvato: {what}.",
        "Ainda não salvo: {what}.",
        "尚未保存：{what}。",
        "未保存：{what}。",
    ],
    save_and_quit: ["💾 Save and quit", "💾 Enregistrer et quitter", "💾 Speichern und beenden", "💾 Guardar y salir", "💾 Salva ed esci", "💾 Salvar e sair", "💾 保存并退出", "💾 保存して終了"],
    quit_anyway: ["Quit without saving", "Quitter sans enregistrer", "Ohne Speichern beenden", "Salir sin guardar", "Esci senza salvare", "Sair sem salvar", "不保存退出", "保存せずに終了"],
    writing: ["Writing…", "Écriture…", "Schreiben…", "Escribiendo…", "Scrittura…", "Gravando…", "正在写入…", "書き込み中…"],
    writing_note: [
        "Do not quit the application or open the file in another program.",
        "Ne quittez pas l'application et n'ouvrez pas le fichier dans un autre programme.",
        "Die Anwendung nicht beenden und die Datei nicht in einem anderen Programm öffnen.",
        "No salga de la aplicación ni abra el archivo en otro programa.",
        "Non chiudere l'applicazione e non aprire il file con un altro programma.",
        "Não saia do aplicativo nem abra o arquivo em outro programa.",
        "请勿退出应用或用其他程序打开该文件。",
        "アプリを終了したり、他のプログラムでこのファイルを開いたりしないでください。",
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
        assert_eq!(Lang::from_locale("ja-JP"), Some(Lang::Japanese));
        assert_eq!(Lang::from_locale("zh-Hans-HK"), Some(Lang::Chinese));
        assert_eq!(Lang::from_locale("zh_CN.UTF-8"), Some(Lang::Chinese));
        assert_eq!(Lang::from_locale("zh-TW"), None);
        assert_eq!(Lang::from_locale("ko-KR"), None);
        assert_eq!(Lang::from_locale(""), None);
        assert_eq!(Lang::English.size(2048), "2.0 KB");
        assert_eq!(Lang::French.size(2048), "2,0 Ko");
        assert_eq!(Lang::German.size(2048), "2,0 KB");
    }
}
