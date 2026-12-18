//! Every text of the interface. Each key lists one translation per language, in the order of
//! `Lang`, so that a missing one does not compile. `{name}` marks a value inserted by `fill`.
//! Details reported by the engine (damaged file, system errors) stay in English.

use std::fmt::Display;

const LANGUAGES: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    /// Simplified characters.
    Chinese,
    #[default]
    English,
    French,
    German,
    Italian,
    Japanese,
    Portuguese,
    Spanish,
}

/// Replaces each `{name}` of `template` by its value.
pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    values
        .iter()
        .fold(template.to_string(), |text, (name, value)| text.replace(&format!("{{{name}}}"), &value.to_string()))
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
        Lang::Chinese,
        Lang::English,
        Lang::French,
        Lang::German,
        Lang::Italian,
        Lang::Japanese,
        Lang::Portuguese,
        Lang::Spanish,
    ];

    /// ISO 639-1 code, as saved in the preferences.
    pub fn code(self) -> &'static str {
        ["zh", "en", "fr", "de", "it", "ja", "pt", "es"][self as usize]
    }

    /// The name of the language in that language, for the selector.
    pub fn native_name(self) -> &'static str {
        ["简体中文", "English", "Français", "Deutsch", "Italiano", "日本語", "Português", "Español"][self as usize]
    }

    /// From a locale name such as "fr-FR" or "pt_BR.UTF-8".
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let locale = locale.trim().to_ascii_lowercase();
        let mut parts = locale.split(['-', '_', '.']);
        let primary = parts.next()?;
        // Only simplified characters are translated: readers of traditional ones are not matched.
        let region: Vec<&str> = parts.collect();
        if primary == "zh" && !region.contains(&"hans") && region.iter().any(|p| ["hant", "tw", "hk", "mo"].contains(p))
        {
            return None;
        }
        Lang::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// A file size with the unit and decimal mark of the language.
    pub fn size(self, bytes: u64) -> String {
        let size = edit::human_size(bytes);
        match self {
            Lang::Chinese | Lang::English | Lang::Japanese => size,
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

// Order: Chinese (simplified), English, French, German, Italian, Japanese, Portuguese (Brazil),
// Spanish.
strings! {
    // Toolbar
    add_line: ["➕ 添加行", "➕ Add line", "➕ Ajouter une ligne", "➕ Neue Zeile", "➕ Aggiungi riga", "➕ 行を追加", "➕ Nova linha", "➕ Añadir línea"],
    delete_n: ["🗑 删除 ({n})", "🗑 Delete ({n})", "🗑 Supprimer ({n})", "🗑 Löschen ({n})", "🗑 Elimina ({n})", "🗑 削除 ({n})", "🗑 Excluir ({n})", "🗑 Eliminar ({n})"],
    delete_n_hint: [
        "将勾选的行标记为删除",
        "Mark the ticked lines for deletion",
        "Marquer les lignes cochées comme à supprimer",
        "Angehakte Zeilen zum Löschen vormerken",
        "Segna le righe selezionate da eliminare",
        "チェックした行を削除対象にします",
        "Marcar as linhas selecionadas para exclusão",
        "Marcar las líneas seleccionadas para eliminarlas",
    ],
    discard: ["放弃更改", "Discard changes", "Tout abandonner", "Verwerfen", "Scarta tutto", "変更を破棄", "Descartar tudo", "Descartar todo"],
    either: ["{a} 或 {b}", "{a} or {b}", "{a} ou {b}", "{a} oder {b}", "{a} o {b}", "{a} または {b}", "{a} ou {b}", "{a} o {b}"],
    encoding: ["编码：", "Encoding:", "Encodage\u{a0}:", "Kodierung:", "Codifica:", "文字コード：", "Codificação:", "Codificación:"],
    export: ["📤 导出…", "📤 Export…", "📤 Exporter…", "📤 Exportieren…", "📤 Esporta…", "📤 書き出し…", "📤 Exportar…", "📤 Exportar…"],
    export_hint: [
        "将此轨道保存为字幕文件（UTF-8）",
        "Save this track as a subtitle file (UTF-8)",
        "Enregistrer cette piste dans un fichier de sous-titres (UTF-8)",
        "Diese Spur als Untertiteldatei speichern (UTF-8)",
        "Salva questa traccia come file di sottotitoli (UTF-8)",
        "このトラックを字幕ファイルとして保存します（UTF-8）",
        "Salvar esta faixa como arquivo de legendas (UTF-8)",
        "Guardar esta pista como archivo de subtítulos (UTF-8)",
    ],
    locked: [
        "保存或放弃更改后才能切换轨道或编码。",
        "Save or discard your changes to switch track or encoding.",
        "Enregistrez ou abandonnez vos modifications pour changer de piste ou d'encodage.",
        "Änderungen speichern oder verwerfen, um Spur oder Kodierung zu wechseln.",
        "Salva o scarta le modifiche per cambiare traccia o codifica.",
        "トラックや文字コードを切り替えるには、変更を保存するか破棄してください。",
        "Salve ou descarte as alterações para trocar de faixa ou codificação.",
        "Guarde o descarte los cambios para cambiar de pista o de codificación.",
    ],
    open: ["📂 打开…", "📂 Open…", "📂 Ouvrir…", "📂 Öffnen…", "📂 Apri…", "📂 開く…", "📂 Abrir…", "📂 Abrir…"],
    redo: ["↻ 重做", "↻ Redo", "↻ Rétablir", "↻ Wiederholen", "↻ Ripeti", "↻ やり直す", "↻ Refazer", "↻ Rehacer"],
    save: ["💾 保存", "💾 Save", "💾 Enregistrer", "💾 Speichern", "💾 Salva", "💾 保存", "💾 Salvar", "💾 Guardar"],
    search: ["🔍 搜索", "🔍 Search", "🔍 Rechercher", "🔍 Suchen", "🔍 Cerca", "🔍 検索", "🔍 Buscar", "🔍 Buscar"],
    subtitle_files: ["字幕", "Subtitles", "Sous-titres", "Untertitel", "Sottotitoli", "字幕", "Legendas", "Subtítulos"],
    try_encoding: [
        "⚠ {enc} 中有无效字节 — 试试 {hint}",
        "⚠ invalid bytes in {enc} — try {hint}",
        "⚠ octets invalides en {enc} — essayer {hint}",
        "⚠ ungültige Bytes in {enc} — {hint} versuchen",
        "⚠ byte non validi in {enc} — prova {hint}",
        "⚠ {enc} では無効なバイトがあります — {hint} を試す",
        "⚠ bytes inválidos em {enc} — tentar {hint}",
        "⚠ bytes no válidos en {enc} — probar {hint}",
    ],
    undo: ["↺ 撤销", "↺ Undo", "↺ Annuler", "↺ Rückgängig", "↺ Annulla", "↺ 元に戻す", "↺ Desfazer", "↺ Deshacer"],
    // Search bar
    close: ["✖ 关闭", "✖ Close", "✖ Fermer", "✖ Schließen", "✖ Chiudi", "✖ 閉じる", "✖ Fechar", "✖ Cerrar"],
    find: ["查找", "Find", "Rechercher", "Suchen", "Trova", "検索する文字列", "Localizar", "Buscar"],
    match_case: [
        "区分大小写",
        "Match case",
        "Respecter la casse",
        "Groß-/Kleinschreibung",
        "Maiuscole/minuscole",
        "大文字と小文字を区別",
        "Diferenciar maiúsculas",
        "Distinguir mayúsculas",
    ],
    matches: [
        "{lines} 行中有 {hits} 处匹配",
        "{hits} match(es) in {lines} line(s)",
        "{hits} résultat(s) dans {lines} ligne(s)",
        "{hits} Treffer in {lines} Zeile(n)",
        "Risultati: {hits}, righe: {lines}",
        "{lines} 行で {hits} 件一致",
        "{hits} resultado(s) em {lines} linha(s)",
        "{hits} resultado(s) en {lines} línea(s)",
    ],
    only_matching: ["只显示匹配行", "Only matching lines", "Résultats seulement", "Nur Treffer", "Solo corrispondenze", "一致する行のみ", "Só correspondências", "Solo coincidencias"],
    replace_all: ["全部替换", "Replace all", "Tout remplacer", "Alle ersetzen", "Sostituisci tutto", "すべて置換", "Substituir tudo", "Reemplazar todo"],
    replace_with: ["替换为", "Replace with", "Remplacer par", "Ersetzen durch", "Sostituisci con", "置換後の文字列", "Substituir por", "Reemplazar por"],
    // List
    add_after: [
        "在第 {n} 行后添加一行",
        "Add a line after line {n}",
        "Ajouter une ligne après la ligne {n}",
        "Neue Zeile nach Zeile {n}",
        "Aggiungi una riga dopo la riga {n}",
        "{n} 行目の後に行を追加",
        "Adicionar uma linha depois da linha {n}",
        "Añadir una línea después de la línea {n}",
    ],
    add_after_new: [
        "在此新行后添加一行",
        "Add a line after this new line",
        "Ajouter une ligne après cette nouvelle ligne",
        "Neue Zeile nach dieser neuen Zeile",
        "Aggiungi una riga dopo questa nuova riga",
        "この新しい行の後に行を追加",
        "Adicionar uma linha depois desta nova linha",
        "Añadir una línea después de esta línea nueva",
    ],
    col_status: ["状态", "Status", "État", "Status", "Stato", "状態", "Estado", "Estado"],
    col_text: ["文本", "Text", "Texte", "Text", "Testo", "テキスト", "Texto", "Texto"],
    col_time: ["时间", "Time", "Temps", "Zeit", "Tempo", "時間", "Tempo", "Tiempo"],
    delete_line: ["删除第 {n} 行", "Delete line {n}", "Supprimer la ligne {n}", "Zeile {n} löschen", "Elimina la riga {n}", "{n} 行目を削除", "Excluir a linha {n}", "Eliminar la línea {n}"],
    end_line: ["第 {n} 行的结束时间", "End of line {n}", "Fin de la ligne {n}", "Ende der Zeile {n}", "Fine della riga {n}", "{n} 行目の終了時間", "Fim da linha {n}", "Fin de la línea {n}"],
    end_new: ["新行的结束时间", "End of new line", "Fin de la nouvelle ligne", "Ende der neuen Zeile", "Fine della nuova riga", "新しい行の終了時間", "Fim da nova linha", "Fin de la línea nueva"],
    hidden_ticked: [
        "{n} 个勾选的行被筛选隐藏",
        "{n} ticked line(s) hidden by the filter",
        "{n} ligne(s) cochée(s) masquée(s) par le filtre",
        "{n} angehakte Zeile(n) durch den Filter verborgen",
        "Righe selezionate nascoste dal filtro: {n}",
        "チェックした {n} 行がフィルターで非表示です",
        "{n} linha(s) selecionada(s) oculta(s) pelo filtro",
        "{n} línea(s) seleccionada(s) oculta(s) por el filtro",
    ],
    line_count: ["{n} 行", "{n} line(s)", "{n} ligne(s)", "{n} Zeile(n)", "Righe: {n}", "{n} 行", "{n} linha(s)", "{n} línea(s)"],
    remove_new: ["移除新行", "Remove new line", "Retirer la nouvelle ligne", "Neue Zeile entfernen", "Rimuovi la nuova riga", "新しい行を取り消す", "Remover a nova linha", "Quitar la línea nueva"],
    restore_line: ["恢复第 {n} 行", "Restore line {n}", "Restaurer la ligne {n}", "Zeile {n} wiederherstellen", "Ripristina la riga {n}", "{n} 行目を復元", "Restaurar a linha {n}", "Restaurar la línea {n}"],
    select_all: ["全选", "Select all", "Tout sélectionner", "Alle auswählen", "Seleziona tutto", "すべて選択", "Selecionar tudo", "Seleccionar todo"],
    select_line: ["选择第 {n} 行", "Select line {n}", "Sélectionner la ligne {n}", "Zeile {n} auswählen", "Seleziona la riga {n}", "{n} 行目を選択", "Selecionar a linha {n}", "Seleccionar la línea {n}"],
    shift_hint: [
        "按住 Shift 点击可勾选一段",
        "Shift+click ticks a range",
        "Maj+clic coche une plage",
        "Umschalt+Klick hakt einen Bereich an",
        "Maiusc+clic seleziona un intervallo",
        "Shift+クリックで範囲をチェック",
        "Shift+clique seleciona um intervalo",
        "Mayús+clic selecciona un intervalo",
    ],
    shown_of: [
        "显示 {shown} / {total} 行",
        "{shown} of {total} line(s) shown",
        "{shown} ligne(s) affichée(s) sur {total}",
        "{shown} von {total} Zeile(n) angezeigt",
        "Righe visibili: {shown} di {total}",
        "{total} 行中 {shown} 行を表示",
        "{shown} de {total} linha(s) exibidas",
        "{shown} de {total} línea(s) visibles",
    ],
    start_line: ["第 {n} 行的开始时间", "Start of line {n}", "Début de la ligne {n}", "Beginn der Zeile {n}", "Inizio della riga {n}", "{n} 行目の開始時間", "Início da linha {n}", "Inicio de la línea {n}"],
    start_new: ["新行的开始时间", "Start of new line", "Début de la nouvelle ligne", "Beginn der neuen Zeile", "Inizio della nuova riga", "新しい行の開始時間", "Início da nova linha", "Inicio de la línea nueva"],
    status_bad_bytes: ["⚠ 无效字节", "⚠ Invalid bytes", "⚠ Octets invalides", "⚠ Ungültige Bytes", "⚠ Byte non validi", "⚠ 無効なバイト", "⚠ Bytes inválidos", "⚠ Bytes no válidos"],
    status_deleted: ["× 已删除", "× Deleted", "× Supprimée", "× Gelöscht", "× Eliminata", "× 削除", "× Excluída", "× Eliminada"],
    status_edited: ["• 已修改", "• Edited", "• Modifiée", "• Geändert", "• Modificata", "• 編集済み", "• Modificada", "• Modificada"],
    status_longer: ["⚠ 超长", "⚠ Longer", "⚠ Plus longue", "⚠ Länger", "⚠ Più lunga", "⚠ 長さ超過", "⚠ Mais longa", "⚠ Más larga"],
    status_new: ["+ 新增", "+ New", "+ Nouvelle", "+ Neu", "+ Nuova", "+ 新規", "+ Nova", "+ Nueva"],
    status_not_in: [
        "⚠ {enc} 无法表示“{ch}”",
        "⚠ '{ch}' not in {enc}",
        "⚠ '{ch}' absent de {enc}",
        "⚠ '{ch}' nicht in {enc}",
        "⚠ '{ch}' assente in {enc}",
        "⚠ 「{ch}」は {enc} にありません",
        "⚠ '{ch}' ausente em {enc}",
        "⚠ '{ch}' no está en {enc}",
    ],
    status_times: ["⚠ 检查时间", "⚠ Check times", "⚠ Temps à revoir", "⚠ Zeiten prüfen", "⚠ Controlla tempi", "⚠ 時間を確認", "⚠ Ver tempos", "⚠ Revisar tiempos"],
    text_hint: ["字幕文本", "Subtitle text", "Texte du sous-titre", "Untertiteltext", "Testo del sottotitolo", "字幕テキスト", "Texto da legenda", "Texto del subtítulo"],
    text_line: ["第 {n} 行的文本", "Text of line {n}", "Texte de la ligne {n}", "Text der Zeile {n}", "Testo della riga {n}", "{n} 行目のテキスト", "Texto da linha {n}", "Texto de la línea {n}"],
    text_new: ["新行的文本", "Text of new line", "Texte de la nouvelle ligne", "Text der neuen Zeile", "Testo della nuova riga", "新しい行のテキスト", "Texto da nova linha", "Texto de la línea nueva"],
    tip_bad_bytes: [
        "请选择正确的编码以读取此行。",
        "Pick the right encoding to read this line.",
        "Choisissez le bon encodage pour lire cette ligne.",
        "Die richtige Kodierung wählen, um diese Zeile zu lesen.",
        "Scegli la codifica corretta per leggere questa riga.",
        "この行を読むには正しい文字コードを選んでください。",
        "Escolha a codificação correta para ler esta linha.",
        "Elija la codificación correcta para leer esta línea.",
    ],
    tip_in_place: [
        "{len}/{cap} 字节：原位写入。",
        "{len} of {cap} bytes: written in place.",
        "{len} octets sur {cap}\u{a0}: écrit sur place.",
        "{len} von {cap} Bytes: wird an Ort und Stelle geschrieben.",
        "{len} di {cap} byte: scrittura sul posto.",
        "{len}/{cap} バイト：その場で書き込みます。",
        "{len} de {cap} bytes: gravado no mesmo lugar.",
        "{len} de {cap} bytes: se escribe en el mismo sitio.",
    ],
    tip_longer: [
        "需要 {len} 字节，只有 {cap} 字节可用：文件末尾将被移动。",
        "{len} bytes for {cap} available: the end of the file will be shifted.",
        "{len} octets pour {cap} disponibles\u{a0}: la fin du fichier sera décalée.",
        "{len} Bytes bei {cap} verfügbaren: Das Dateiende wird verschoben.",
        "{len} byte per {cap} disponibili: la fine del file sarà spostata.",
        "{len} バイト必要ですが、使えるのは {cap} バイトです。ファイルの末尾がずれます。",
        "{len} bytes para {cap} disponíveis: o final do arquivo será deslocado.",
        "{len} bytes para {cap} disponibles: se desplazará el final del archivo.",
    ],
    tip_times: [
        "请使用 h:mm:ss.mmm 格式，结束时间须晚于开始时间。",
        "Use h:mm:ss.mmm, with the end after the start.",
        "Format h:mm:ss.mmm, la fin après le début.",
        "Format h:mm:ss.mmm, Ende nach Beginn.",
        "Formato h:mm:ss.mmm, con la fine dopo l'inizio.",
        "h:mm:ss.mmm の形式で、終了は開始より後にしてください。",
        "Formato h:mm:ss.mmm, com o fim depois do início.",
        "Formato h:mm:ss.mmm, con el fin después del inicio.",
    ],
    // Empty window
    empty_hint: [
        "编辑其中的文本字幕（SRT、ASS、WebVTT）",
        "to edit its text subtitles (SRT, ASS, WebVTT)",
        "pour modifier ses sous-titres texte (SRT, ASS, WebVTT)",
        "um die Textuntertitel zu bearbeiten (SRT, ASS, WebVTT)",
        "per modificarne i sottotitoli testuali (SRT, ASS, WebVTT)",
        "テキスト字幕（SRT・ASS・WebVTT）を編集できます",
        "para editar as legendas de texto (SRT, ASS, WebVTT)",
        "para editar sus subtítulos de texto (SRT, ASS, WebVTT)",
    ],
    empty_note: [
        "更改直接写入文件：视频绝不会重新编码。",
        "Changes are written straight into the file: the video is never re-encoded.",
        "Les modifications sont écrites directement dans le fichier\u{a0}: la vidéo n'est jamais réencodée.",
        "Änderungen werden direkt in die Datei geschrieben: Das Video wird nie neu kodiert.",
        "Le modifiche vengono scritte direttamente nel file: il video non viene mai ricodificato.",
        "変更はファイルに直接書き込まれます。映像が再エンコードされることはありません。",
        "As alterações são gravadas direto no arquivo: o vídeo nunca é recodificado.",
        "Los cambios se escriben directamente en el archivo: el vídeo nunca se recodifica.",
    ],
    empty_title: [
        "将 .mkv 文件拖到此处",
        "Drop an .mkv file here",
        "Déposez un fichier .mkv ici",
        ".mkv-Datei hier ablegen",
        "Trascina qui un file .mkv",
        ".mkv ファイルをここにドロップ",
        "Solte um arquivo .mkv aqui",
        "Suelte aquí un archivo .mkv",
    ],
    open_file: ["打开文件…", "Open a file…", "Ouvrir un fichier…", "Datei öffnen…", "Apri un file…", "ファイルを開く…", "Abrir um arquivo…", "Abrir un archivo…"],
    // Status bar and messages
    busy_close: [
        "正在写入：请稍候再关闭窗口。",
        "Writing in progress: wait before closing the window.",
        "Écriture en cours\u{a0}: patientez avant de fermer la fenêtre.",
        "Schreibvorgang läuft: Vor dem Schließen des Fensters bitte warten.",
        "Scrittura in corso: attendi prima di chiudere la finestra.",
        "書き込み中です。ウィンドウを閉じるのはお待ちください。",
        "Gravação em andamento: aguarde antes de fechar a janela.",
        "Escritura en curso: espere antes de cerrar la ventana.",
    ],
    completed: [
        "一次中断的写入已自动完成。",
        "An interrupted write was completed automatically.",
        "Une écriture interrompue a été terminée automatiquement.",
        "Ein unterbrochener Schreibvorgang wurde automatisch abgeschlossen.",
        "Una scrittura interrotta è stata completata automaticamente.",
        "中断した書き込みを自動的に完了しました。",
        "Uma gravação interrompida foi concluída automaticamente.",
        "Se ha completado automáticamente una escritura interrumpida.",
    ],
    detected: [
        "检测到的编码：{enc}。如果文字显示不正确，请在列表中选择其他编码。",
        "Encoding detected: {enc}. If the text looks wrong, pick another one in the list.",
        "Encodage détecté\u{a0}: {enc}. Si le texte paraît incorrect, choisissez-en un autre dans la liste.",
        "Erkannte Kodierung: {enc}. Falls der Text falsch aussieht, eine andere aus der Liste wählen.",
        "Codifica rilevata: {enc}. Se il testo sembra errato, scegline un'altra dall'elenco.",
        "文字コードを {enc} と判定しました。文字が正しくない場合は、一覧から別のものを選んでください。",
        "Codificação detectada: {enc}. Se o texto parecer errado, escolha outra na lista.",
        "Codificación detectada: {enc}. Si el texto se ve mal, elija otra en la lista.",
    ],
    effect_in_place: [
        "原位写入（{bytes}）：文件大小不变。",
        "Written in place ({bytes}): the file size does not change.",
        "Écriture sur place ({bytes})\u{a0}: la taille du fichier ne change pas.",
        "Schreiben an Ort und Stelle ({bytes}): Die Dateigröße bleibt gleich.",
        "Scrittura sul posto ({bytes}): la dimensione del file non cambia.",
        "その場で書き込みます（{bytes}）。ファイルサイズは変わりません。",
        "Gravação no mesmo lugar ({bytes}): o tamanho do arquivo não muda.",
        "Escritura en el mismo sitio ({bytes}): el tamaño del archivo no cambia.",
    ],
    effect_none: ["没有需要写入的内容。", "Nothing to write.", "Rien à écrire.", "Nichts zu schreiben.", "Niente da scrivere.", "書き込む内容はありません。", "Nada a gravar.", "Nada que escribir."],
    effect_rewrite: [
        "文件末尾将被移动：需重写 {size}，并占用同样大小的临时磁盘空间；文件大小从 {from} 变为 {to}。",
        "The end of the file will be shifted: {size} rewritten, using as much temporary disk space; the file goes from {from} to {to}.",
        "La fin du fichier sera décalée\u{a0}: {size} à réécrire, avec autant d'espace disque temporaire\u{a0}; le fichier passe de {from} à {to}.",
        "Das Dateiende wird verschoben: {size} werden neu geschrieben, mit ebenso viel temporärem Speicherplatz; die Dateigröße ändert sich von {from} auf {to}.",
        "La fine del file sarà spostata: {size} da riscrivere, con altrettanto spazio temporaneo su disco; il file passa da {from} a {to}.",
        "ファイルの末尾がずれます。{size} を書き直し、同じ容量の一時ディスク領域を使います。ファイルサイズは {from} から {to} になります。",
        "O final do arquivo será deslocado: {size} a regravar, usando o mesmo espaço temporário em disco; o arquivo passa de {from} para {to}.",
        "Se desplazará el final del archivo: {size} por reescribir, con el mismo espacio temporal en disco; el archivo pasa de {from} a {to}.",
    ],
    export_damaged: [
        "已导出，但有 {n} 行包含在 {enc} 中无效的字节，已用占位符替换。请选择正确的编码后重新导出。",
        "Exported, but {n} line(s) have bytes that are invalid in {enc} and were replaced by a placeholder. Choose the right encoding and export again.",
        "Exporté, mais {n} ligne(s) contiennent des octets invalides en {enc}, remplacés par un caractère de substitution. Choisissez le bon encodage et exportez à nouveau.",
        "Exportiert, aber {n} Zeile(n) enthalten in {enc} ungültige Bytes, die durch ein Ersatzzeichen ersetzt wurden. Die richtige Kodierung wählen und erneut exportieren.",
        "Esportato, ma le righe con byte non validi in {enc} sono {n}: i byte sono stati sostituiti da un segnaposto. Scegli la codifica corretta ed esporta di nuovo.",
        "書き出しましたが、{n} 行に {enc} では無効なバイトがあり、代替文字に置き換えました。正しい文字コードを選んで、もう一度書き出してください。",
        "Exportado, mas {n} linha(s) têm bytes inválidos em {enc}, substituídos por um caractere de preenchimento. Escolha a codificação correta e exporte novamente.",
        "Exportado, pero {n} línea(s) tienen bytes no válidos en {enc}, sustituidos por un carácter de reemplazo. Elija la codificación correcta y vuelva a exportar.",
    ],
    export_failed: [
        "导出失败：{e}",
        "Export failed: {e}",
        "Échec de l'export\u{a0}: {e}",
        "Export fehlgeschlagen: {e}",
        "Esportazione non riuscita: {e}",
        "書き出しに失敗しました：{e}",
        "Falha na exportação: {e}",
        "Error al exportar: {e}",
    ],
    exported: [
        "已将 {n} 行导出到 {name}（UTF-8）。",
        "{n} line(s) exported to {name} (UTF-8).",
        "{n} ligne(s) exportée(s) vers {name} (UTF-8).",
        "{n} Zeile(n) nach {name} exportiert (UTF-8).",
        "Righe esportate in {name}: {n} (UTF-8).",
        "{n} 行を {name} に書き出しました（UTF-8）。",
        "{n} linha(s) exportadas para {name} (UTF-8).",
        "{n} línea(s) exportadas a {name} (UTF-8).",
    ],
    exported_unsaved: [
        "已将 {n} 行导出到 {name}（UTF-8，包含未保存的更改）。",
        "{n} line(s) exported to {name} (UTF-8, unsaved changes included).",
        "{n} ligne(s) exportée(s) vers {name} (UTF-8, modifications non enregistrées comprises).",
        "{n} Zeile(n) nach {name} exportiert (UTF-8, mit ungespeicherten Änderungen).",
        "Righe esportate in {name}: {n} (UTF-8, comprese le modifiche non salvate).",
        "{n} 行を {name} に書き出しました（UTF-8、未保存の変更を含む）。",
        "{n} linha(s) exportadas para {name} (UTF-8, incluindo as alterações não salvas).",
        "{n} línea(s) exportadas a {name} (UTF-8, incluidos los cambios sin guardar).",
    ],
    idle_hint: [
        "更改在保存前只保留在这里。",
        "Changes stay here until you save them.",
        "Les modifications restent ici jusqu'à l'enregistrement.",
        "Änderungen bleiben hier, bis Sie speichern.",
        "Le modifiche restano qui finché non le salvi.",
        "変更は保存するまでここに保持されます。",
        "As alterações ficam aqui até você salvar.",
        "Los cambios se quedan aquí hasta que los guarde.",
    ],
    journal_failed: [
        "无法根据日志恢复：{e}",
        "Could not recover from the journal: {e}",
        "Reprise depuis le journal impossible\u{a0}: {e}",
        "Wiederherstellung aus dem Journal fehlgeschlagen: {e}",
        "Impossibile ripristinare dal journal: {e}",
        "ジャーナルから復旧できませんでした：{e}",
        "Não foi possível recuperar pelo diário: {e}",
        "No se pudo recuperar desde el diario: {e}",
    ],
    language: ["语言", "Language", "Langue", "Sprache", "Lingua", "言語", "Idioma", "Idioma"],
    line_times: ["第 {n} 行：请使用 h:mm:ss.mmm 格式，结束时间须晚于开始时间。", "Line {n}: use h:mm:ss.mmm, with the end after the start.", "Ligne {n}\u{a0}: format h:mm:ss.mmm, la fin après le début.", "Zeile {n}: Format h:mm:ss.mmm, Ende nach Beginn.", "Riga {n}: formato h:mm:ss.mmm, con la fine dopo l'inizio.", "{n} 行目：h:mm:ss.mmm の形式で、終了は開始より後にしてください。", "Linha {n}: formato h:mm:ss.mmm, com o fim depois do início.", "Línea {n}: formato h:mm:ss.mmm, con el fin después del inicio."],
    list_separator: ["，", ", ", ", ", ", ", ", ", "、", ", ", ", "],
    marked_deleted: [
        "已将 {n} 行标记为删除：保存时从文件中移除。",
        "{n} line(s) marked for deletion: removed from the file when you save.",
        "{n} ligne(s) à supprimer\u{a0}: retirées du fichier à l'enregistrement.",
        "{n} Zeile(n) zum Löschen vorgemerkt: Beim Speichern aus der Datei entfernt.",
        "Righe da eliminare: {n}. Saranno rimosse dal file al salvataggio.",
        "{n} 行を削除対象にしました。保存するとファイルから削除されます。",
        "{n} linha(s) a excluir: removidas do arquivo ao salvar.",
        "{n} línea(s) por eliminar: se quitan del archivo al guardar.",
    ],
    n_added: ["新增 {n} 行", "{n} added", "{n} ajoutée(s)", "{n} neu", "aggiunte: {n}", "追加 {n} 行", "{n} adicionada(s)", "{n} añadida(s)"],
    n_deleted: ["删除 {n} 行", "{n} deleted", "{n} supprimée(s)", "{n} gelöscht", "eliminate: {n}", "削除 {n} 行", "{n} excluída(s)", "{n} eliminada(s)"],
    n_edited: ["修改 {n} 行", "{n} edited", "{n} modifiée(s)", "{n} geändert", "modificate: {n}", "編集 {n} 行", "{n} modificada(s)", "{n} modificada(s)"],
    new_times: [
        "新行：请使用 h:mm:ss.mmm 格式，结束时间须晚于开始时间。",
        "New line: use h:mm:ss.mmm, with the end after the start.",
        "Nouvelle ligne\u{a0}: format h:mm:ss.mmm, la fin après le début.",
        "Neue Zeile: Format h:mm:ss.mmm, Ende nach Beginn.",
        "Nuova riga: formato h:mm:ss.mmm, con la fine dopo l'inizio.",
        "新しい行：h:mm:ss.mmm の形式で、終了は開始より後にしてください。",
        "Nova linha: formato h:mm:ss.mmm, com o fim depois do início.",
        "Línea nueva: formato h:mm:ss.mmm, con el fin después del inicio.",
    ],
    new_without_text: [
        "请输入 {time} 处新行的文本。",
        "Type the text of the new line at {time}.",
        "Saisissez le texte de la nouvelle ligne à {time}.",
        "Den Text der neuen Zeile bei {time} eingeben.",
        "Scrivi il testo della nuova riga a {time}.",
        "{time} の新しい行のテキストを入力してください。",
        "Digite o texto da nova linha em {time}.",
        "Escriba el texto de la línea nueva en {time}.",
    ],
    no_cluster: [
        "该时间距视频太远：文件中没有位置可以容纳这一行。",
        "This time is too far from the video: no part of the file can hold the line.",
        "Ce temps est trop éloigné de la vidéo\u{a0}: aucune partie du fichier ne peut accueillir la ligne.",
        "Diese Zeit liegt zu weit vom Video entfernt: Kein Teil der Datei kann die Zeile aufnehmen.",
        "Questo tempo è troppo lontano dal video: nessuna parte del file può contenere la riga.",
        "この時間は映像から離れすぎているため、ファイル内に行を格納できる場所がありません。",
        "Este tempo está longe demais do vídeo: nenhuma parte do arquivo pode conter a linha.",
        "Este tiempo está demasiado lejos del vídeo: ninguna parte del archivo puede contener la línea.",
    ],
    no_room: [
        "空间不足：需要移动文件末尾（约 {size}）。",
        "Not enough room: the end of the file has to be shifted (about {size}).",
        "Place insuffisante\u{a0}: la fin du fichier doit être décalée (environ {size}).",
        "Nicht genug Platz: Das Dateiende muss verschoben werden (etwa {size}).",
        "Spazio insufficiente: bisogna spostare la fine del file (circa {size}).",
        "空き領域が足りません。ファイルの末尾をずらす必要があります（約 {size}）。",
        "Espaço insuficiente: é preciso deslocar o final do arquivo (cerca de {size}).",
        "No hay espacio suficiente: hay que desplazar el final del archivo (unos {size}).",
    ],
    no_text_track: [
        "此文件没有文本字幕轨道（SRT/ASS/WebVTT）。",
        "This file has no text subtitle track (SRT/ASS/WebVTT).",
        "Ce fichier n'a aucune piste de sous-titres texte (SRT/ASS/WebVTT).",
        "Diese Datei hat keine Textuntertitelspur (SRT/ASS/WebVTT).",
        "Questo file non ha tracce di sottotitoli testuali (SRT/ASS/WebVTT).",
        "このファイルにはテキスト字幕トラック（SRT/ASS/WebVTT）がありません。",
        "Este arquivo não tem nenhuma faixa de legendas de texto (SRT/ASS/WebVTT).",
        "Este archivo no tiene ninguna pista de subtítulos de texto (SRT/ASS/WebVTT).",
    ],
    not_mkv: [
        "“{path}”不是 .mkv 文件：只接受 .mkv 文件。",
        "'{path}' is not an .mkv file: only .mkv files are accepted.",
        "«\u{a0}{path}\u{a0}» n'est pas un fichier .mkv\u{a0}: seuls les fichiers .mkv sont acceptés.",
        "'{path}' ist keine .mkv-Datei: Nur .mkv-Dateien werden akzeptiert.",
        "'{path}' non è un file .mkv: sono accettati solo file .mkv.",
        "「{path}」は .mkv ファイルではありません。開けるのは .mkv ファイルのみです。",
        "'{path}' não é um arquivo .mkv: somente arquivos .mkv são aceitos.",
        "'{path}' no es un archivo .mkv: solo se admiten archivos .mkv.",
    ],
    only_encoded_tracks: [
        "此文件的文本字幕轨道经过压缩或加密，暂不支持。",
        "The text subtitle tracks of this file are compressed or encrypted, which is not supported.",
        "Les pistes de sous-titres texte de ce fichier sont compressées ou chiffrées, ce qui n'est pas pris en charge.",
        "Die Textuntertitelspuren dieser Datei sind komprimiert oder verschlüsselt, was nicht unterstützt wird.",
        "Le tracce di sottotitoli testuali di questo file sono compresse o cifrate: non sono supportate.",
        "このファイルのテキスト字幕トラックは圧縮または暗号化されているため、対応していません。",
        "As faixas de legendas de texto deste arquivo estão compactadas ou criptografadas, o que não é suportado.",
        "Las pistas de subtítulos de texto de este archivo están comprimidas o cifradas, y eso no se admite.",
    ],
    pending: [
        "待保存：{what}。{effect}",
        "To save: {what}. {effect}",
        "À enregistrer\u{a0}: {what}. {effect}",
        "Zu speichern: {what}. {effect}",
        "Da salvare: {what}. {effect}",
        "未保存：{what}。{effect}",
        "A salvar: {what}. {effect}",
        "Por guardar: {what}. {effect}",
    ],
    read_failed: [
        "无法读取字幕：{e}",
        "Could not read the subtitles: {e}",
        "Lecture des sous-titres impossible\u{a0}: {e}",
        "Untertitel konnten nicht gelesen werden: {e}",
        "Impossibile leggere i sottotitoli: {e}",
        "字幕を読み込めませんでした：{e}",
        "Não foi possível ler as legendas: {e}",
        "No se pudieron leer los subtítulos: {e}",
    ],
    redone: ["已重做：{what}。", "Redone: {what}.", "Rétabli\u{a0}: {what}.", "Wiederholt: {what}.", "Ripetuto: {what}.", "やり直しました：{what}。", "Refeito: {what}.", "Rehecho: {what}."],
    rejected: ["文件被拒绝：{e}", "File rejected: {e}", "Fichier refusé\u{a0}: {e}", "Datei abgelehnt: {e}", "File rifiutato: {e}", "ファイルを開けません：{e}", "Arquivo recusado: {e}", "Archivo rechazado: {e}"],
    replaced: [
        "在 {lines} 行中替换了 {hits} 处 — 尚未保存。",
        "{hits} replacement(s) in {lines} line(s) — not saved yet.",
        "{hits} remplacement(s) dans {lines} ligne(s) — pas encore enregistré.",
        "{hits} Ersetzung(en) in {lines} Zeile(n) — noch nicht gespeichert.",
        "Sostituzioni: {hits}, righe: {lines} — non ancora salvate.",
        "{lines} 行で {hits} 件を置換しました — まだ保存されていません。",
        "{hits} substituição(ões) em {lines} linha(s) — ainda não salvas.",
        "{hits} reemplazo(s) en {lines} línea(s) — aún sin guardar.",
    ],
    rolled_back: [
        "一次中断的写入已回滚（文件已恢复）。",
        "An interrupted write was rolled back (file restored).",
        "Une écriture interrompue a été annulée (fichier restauré).",
        "Ein unterbrochener Schreibvorgang wurde rückgängig gemacht (Datei wiederhergestellt).",
        "Una scrittura interrotta è stata annullata (file ripristinato).",
        "中断した書き込みを取り消しました（ファイルは復元されました）。",
        "Uma gravação interrompida foi revertida (arquivo restaurado).",
        "Se ha revertido una escritura interrumpida (archivo restaurado).",
    ],
    saved_in_place: [
        "已保存：{what}。{total} 字节中更改了 {changed} 字节，文件大小不变。",
        "Saved: {what}. {changed} of {total} bytes changed, file size unchanged.",
        "Enregistré\u{a0}: {what}. {changed} octets modifiés sur {total}, taille du fichier inchangée.",
        "Gespeichert: {what}. {changed} von {total} Bytes geändert, Dateigröße unverändert.",
        "Salvato: {what}. {changed} di {total} byte modificati, dimensione del file invariata.",
        "保存しました：{what}。{total} バイト中 {changed} バイトを変更し、ファイルサイズは変わりません。",
        "Salvo: {what}. {changed} de {total} bytes alterados, tamanho do arquivo inalterado.",
        "Guardado: {what}. {changed} de {total} bytes cambiados, tamaño del archivo sin cambios.",
    ],
    saved_nothing: ["没有需要保存的内容。", "Nothing to save.", "Rien à enregistrer.", "Nichts zu speichern.", "Niente da salvare.", "保存する内容はありません。", "Nada a salvar.", "Nada que guardar."],
    saved_rewrite: [
        "已保存：{what}。文件末尾已移动（重写 {size}；{from} 变为 {to}）。",
        "Saved: {what}. End of the file shifted ({size} rewritten; {from} to {to}).",
        "Enregistré\u{a0}: {what}. Fin du fichier décalée ({size} réécrits\u{a0}; de {from} à {to}).",
        "Gespeichert: {what}. Dateiende verschoben ({size} neu geschrieben; von {from} auf {to}).",
        "Salvato: {what}. Fine del file spostata ({size} riscritti; da {from} a {to}).",
        "保存しました：{what}。ファイルの末尾をずらしました（{size} を書き直し、{from} から {to}）。",
        "Salvo: {what}. Final do arquivo deslocado ({size} regravados; de {from} para {to}).",
        "Guardado: {what}. Final del archivo desplazado ({size} reescritos; de {from} a {to}).",
    ],
    settings_failed: [
        "无法保存语言选择：{e}",
        "The language choice could not be saved: {e}",
        "Le choix de la langue n'a pas pu être enregistré\u{a0}: {e}",
        "Die Sprachwahl konnte nicht gespeichert werden: {e}",
        "Impossibile salvare la lingua scelta: {e}",
        "言語の設定を保存できませんでした：{e}",
        "Não foi possível salvar o idioma escolhido: {e}",
        "No se pudo guardar el idioma elegido: {e}",
    ],
    skipped_tracks: [
        "有 {n} 个压缩或加密的字幕轨道未显示：暂不支持编辑。",
        "{n} compressed or encrypted subtitle track(s) are not shown: editing them is not supported.",
        "{n} piste(s) de sous-titres compressée(s) ou chiffrée(s) non affichée(s)\u{a0}: leur modification n'est pas prise en charge.",
        "{n} komprimierte oder verschlüsselte Untertitelspur(en) ausgeblendet: Bearbeiten wird nicht unterstützt.",
        "Tracce di sottotitoli compresse o cifrate non mostrate: {n}. La loro modifica non è supportata.",
        "圧縮または暗号化された字幕トラック {n} 個は表示していません（編集には対応していません）。",
        "{n} faixa(s) de legendas compactadas ou criptografadas não são exibidas: não é possível editá-las.",
        "No se muestran {n} pista(s) de subtítulos comprimidas o cifradas: no se pueden editar.",
    ],
    track: ["字幕轨道", "Subtitle track", "Piste de sous-titres", "Untertitelspur", "Traccia dei sottotitoli", "字幕トラック", "Faixa de legendas", "Pista de subtítulos"],
    track_missing: ["找不到该轨道。", "Track not found.", "Piste introuvable.", "Spur nicht gefunden.", "Traccia non trovata.", "トラックが見つかりません。", "Faixa não encontrada.", "Pista no encontrada."],
    undone: ["已撤销：{what}。", "Undone: {what}.", "Annulé\u{a0}: {what}.", "Rückgängig: {what}.", "Annullato: {what}.", "元に戻しました：{what}。", "Desfeito: {what}.", "Deshecho: {what}."],
    unmappable: [
        "第 {n} 行：{enc} 无法写入“{ch}”。",
        "Line {n}: '{ch}' cannot be written in {enc}.",
        "Ligne {n}\u{a0}: «\u{a0}{ch}\u{a0}» ne peut pas être écrit en {enc}.",
        "Zeile {n}: '{ch}' kann nicht in {enc} geschrieben werden.",
        "Riga {n}: '{ch}' non può essere scritto in {enc}.",
        "{n} 行目：「{ch}」は {enc} で書き込めません。",
        "Linha {n}: '{ch}' não pode ser gravado em {enc}.",
        "Línea {n}: '{ch}' no se puede escribir en {enc}.",
    ],
    unmappable_new: [
        "{enc} 无法写入“{ch}”。",
        "'{ch}' cannot be written in {enc}.",
        "«\u{a0}{ch}\u{a0}» ne peut pas être écrit en {enc}.",
        "'{ch}' kann nicht in {enc} geschrieben werden.",
        "'{ch}' non può essere scritto in {enc}.",
        "「{ch}」は {enc} で書き込めません。",
        "'{ch}' não pode ser gravado em {enc}.",
        "'{ch}' no se puede escribir en {enc}.",
    ],
    unsaved_open: [
        "有未保存的更改：请先保存或放弃，再打开其他文件。",
        "There are unsaved changes: save or discard them before opening another file.",
        "Des modifications ne sont pas enregistrées\u{a0}: enregistrez-les ou abandonnez-les avant d'ouvrir un autre fichier.",
        "Es gibt ungespeicherte Änderungen: Vor dem Öffnen einer anderen Datei speichern oder verwerfen.",
        "Ci sono modifiche non salvate: salvale o scartale prima di aprire un altro file.",
        "未保存の変更があります。別のファイルを開く前に保存するか破棄してください。",
        "Há alterações não salvas: salve-as ou descarte-as antes de abrir outro arquivo.",
        "Hay cambios sin guardar: guárdelos o descártelos antes de abrir otro archivo.",
    ],
    what_line: ["第 {n} 行", "line {n}", "ligne {n}", "Zeile {n}", "riga {n}", "{n} 行目", "linha {n}", "línea {n}"],
    what_lines: ["{n} 行", "{n} lines", "{n} lignes", "{n} Zeilen", "{n} righe", "{n} 行", "{n} linhas", "{n} líneas"],
    what_new: ["一个新行", "a new line", "une nouvelle ligne", "eine neue Zeile", "una nuova riga", "新しい行", "uma nova linha", "una línea nueva"],
    write_failed: [
        "写入失败：{e}",
        "Write failed: {e}",
        "Échec de l'écriture\u{a0}: {e}",
        "Schreiben fehlgeschlagen: {e}",
        "Scrittura non riuscita: {e}",
        "書き込みに失敗しました：{e}",
        "Falha na gravação: {e}",
        "Error de escritura: {e}",
    ],
    // Dialogs
    cancel: ["取消", "Cancel", "Annuler", "Abbrechen", "Annulla", "キャンセル", "Cancelar", "Cancelar"],
    quit_anyway: ["不保存退出", "Quit without saving", "Quitter sans enregistrer", "Ohne Speichern beenden", "Esci senza salvare", "保存せずに終了", "Sair sem salvar", "Salir sin guardar"],
    quit_body: [
        "尚未保存：{what}。",
        "Not saved yet: {what}.",
        "Pas encore enregistré\u{a0}: {what}.",
        "Noch nicht gespeichert: {what}.",
        "Non ancora salvato: {what}.",
        "未保存：{what}。",
        "Ainda não salvo: {what}.",
        "Sin guardar: {what}.",
    ],
    quit_title: [
        "要保存更改吗？",
        "Save your changes?",
        "Enregistrer les modifications\u{a0}?",
        "Änderungen speichern?",
        "Salvare le modifiche?",
        "変更を保存しますか？",
        "Salvar as alterações?",
        "¿Guardar los cambios?",
    ],
    rewrite_and_save: ["重写并保存", "Rewrite and save", "Réécrire et enregistrer", "Neu schreiben und speichern", "Riscrivi e salva", "書き直して保存", "Regravar e salvar", "Reescribir y guardar"],
    rewrite_note: [
        "大文件可能需要一些时间。期间请勿退出。",
        "This can take a while on a large file. Do not quit meanwhile.",
        "Cela peut être long sur un gros fichier. Ne quittez pas pendant ce temps.",
        "Bei großen Dateien kann das dauern. Währenddessen nicht beenden.",
        "Con un file grande può richiedere tempo. Non uscire nel frattempo.",
        "大きなファイルでは時間がかかることがあります。その間は終了しないでください。",
        "Pode demorar em um arquivo grande. Não saia enquanto isso.",
        "Puede tardar en un archivo grande. No salga mientras tanto.",
    ],
    rewrite_title: [
        "要重写文件末尾吗？",
        "Rewrite the end of the file?",
        "Réécrire la fin du fichier\u{a0}?",
        "Dateiende neu schreiben?",
        "Riscrivere la fine del file?",
        "ファイルの末尾を書き直しますか？",
        "Regravar o final do arquivo?",
        "¿Reescribir el final del archivo?",
    ],
    save_and_quit: ["💾 保存并退出", "💾 Save and quit", "💾 Enregistrer et quitter", "💾 Speichern und beenden", "💾 Salva ed esci", "💾 保存して終了", "💾 Salvar e sair", "💾 Guardar y salir"],
    writing: ["正在写入…", "Writing…", "Écriture…", "Schreiben…", "Scrittura…", "書き込み中…", "Gravando…", "Escribiendo…"],
    writing_note: [
        "请勿退出应用或用其他程序打开该文件。",
        "Do not quit the application or open the file in another program.",
        "Ne quittez pas l'application et n'ouvrez pas le fichier dans un autre programme.",
        "Die Anwendung nicht beenden und die Datei nicht in einem anderen Programm öffnen.",
        "Non chiudere l'applicazione e non aprire il file con un altro programma.",
        "アプリを終了したり、他のプログラムでこのファイルを開いたりしないでください。",
        "Não saia do aplicativo nem abra o arquivo em outro programa.",
        "No salga de la aplicación ni abra el archivo en otro programa.",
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
                assert_eq!(placeholders(text), placeholders(texts[Lang::English as usize]), "{key} in {lang:?}");
            }
        }
    }

    #[test]
    fn locales_and_sizes() {
        assert_eq!(Lang::from_locale("zh-Hans-HK"), Some(Lang::Chinese));
        assert_eq!(Lang::from_locale("zh_CN.UTF-8"), Some(Lang::Chinese));
        assert_eq!(Lang::from_locale("zh-TW"), None);
        assert_eq!(Lang::from_locale("fr-FR"), Some(Lang::French));
        assert_eq!(Lang::from_locale("DE"), Some(Lang::German));
        assert_eq!(Lang::from_locale("ja-JP"), Some(Lang::Japanese));
        assert_eq!(Lang::from_locale("pt_BR.UTF-8"), Some(Lang::Portuguese));
        assert_eq!(Lang::from_locale("ko-KR"), None);
        assert_eq!(Lang::from_locale(""), None);
        assert_eq!(Lang::English.size(2048), "2.0 KB");
        assert_eq!(Lang::French.size(2048), "2,0 Ko");
        assert_eq!(Lang::German.size(2048), "2,0 KB");
    }
}
