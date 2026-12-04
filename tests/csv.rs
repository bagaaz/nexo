//! Importação/exportação CSV: dialetos do Excel, campos com aspas/quebras, ida e volta, linhas ruins e duplicatas.
use nexo::db::{CreateIssueInput, Db, IssueFilter};

fn setup() -> (Db, String) {
    let db = Db::open_in_memory().unwrap();
    let p = db.create_project("CSV", "CSV", "", "").unwrap();
    (db, p.id)
}
fn names(db: &Db, pid: &str) -> Vec<String> {
    let mut v: Vec<String> = db.list_issues(&IssueFilter { project_id: Some(pid.into()), ..Default::default() }).unwrap().into_iter().map(|i| i.name).collect();
    v.sort();
    v
}

#[test]
fn excel_dialects_import_the_same() {
    // vírgula+LF, ponto e vírgula (Excel pt-BR), CRLF e BOM no início
    for (tag, csv) in [
        ("virgula", "nome,prioridade\nA,alta\nB,baixa\n"),
        ("ponto e virgula", "nome;prioridade\nA;alta\nB;baixa\n"),
        ("crlf", "nome,prioridade\r\nA,alta\r\nB,baixa\r\n"),
        ("bom", "\u{feff}nome;prioridade\r\nA;alta\r\nB;baixa"),
    ] {
        let (db, pid) = setup();
        let (ok, errs) = db.import_issues_csv(&pid, csv, false).unwrap();
        assert_eq!((ok, errs.len()), (2, 0), "{tag}: {errs:?}");
        let prios: Vec<String> = db.list_issues(&IssueFilter { project_id: Some(pid.clone()), order_by: Some("priority".into()), ..Default::default() }).unwrap().into_iter().map(|i| i.priority).collect();
        assert_eq!(prios, ["high", "low"], "{tag}: prioridade em português traduzida");
        assert_eq!(names(&db, &pid), ["A", "B"], "{tag}");
    }
}

#[test]
fn quoted_fields_keep_commas_quotes_and_newlines() {
    let (db, pid) = setup();
    let csv = "nome,descricao\n\"Com, vírgula\",\"linha 1\nlinha 2 com \"\"aspas\"\"\"\n\"Só aspas\"\"\",x\n";
    let (ok, errs) = db.import_issues_csv(&pid, csv, false).unwrap();
    assert_eq!((ok, errs.len()), (2, 0), "{errs:?}");
    assert_eq!(names(&db, &pid), ["Com, vírgula", "Só aspas\""]);
    let d = db.list_issues(&IssueFilter { search: Some("aspas".into()), ..Default::default() }).unwrap();
    assert!(d.iter().any(|i| i.description_stripped.contains("linha 1 linha 2 com \"aspas\"")), "{:?}", d.iter().map(|i| &i.description_stripped).collect::<Vec<_>>());
}

#[test]
fn html_in_description_is_escaped_not_executed() {
    let (db, pid) = setup();
    db.import_issues_csv(&pid, "nome,descricao\nX,\"<script>alert(1)</script> & mais\"\n", false).unwrap();
    let i = &db.list_issues(&IssueFilter { project_id: Some(pid), ..Default::default() }).unwrap()[0];
    assert!(!i.description_html.contains("<script>"), "{}", i.description_html);
    assert!(i.description_html.contains("&lt;script&gt;") && i.description_html.contains("&amp;"));
}

#[test]
fn export_then_import_roundtrips_including_formula_guard() {
    let (db, pid) = setup();
    let mk = |name: &str, prio: &str| db.create_issue(CreateIssueInput { project_id: pid.clone(), name: name.into(), priority: Some(prio.into()), ..Default::default() }).unwrap();
    mk("=SOMA(A1:A2)", "urgent");
    mk("Normal, com \"aspas\"", "low");
    mk("@menção", "none");
    let csv = db.export_issues_csv().unwrap();
    assert!(csv.contains("\"'=SOMA(A1:A2)\""), "fórmula precisa sair com apóstrofo: {csv}");
    assert!(csv.contains("\"'@menção\""));

    let (db2, pid2) = setup();
    let (ok, errs) = db2.import_issues_csv(&pid2, &csv, false).unwrap();
    assert_eq!(ok, db.list_issues(&IssueFilter::default()).unwrap().len(), "{errs:?}");
    let got = names(&db2, &pid2);
    for n in ["=SOMA(A1:A2)", "Normal, com \"aspas\"", "@menção"] {
        assert!(got.contains(&n.to_string()), "{n:?} não voltou igual: {got:?}");
    }
}

#[test]
fn bad_rows_are_reported_without_aborting_the_rest() {
    let (db, pid) = setup();
    let csv = "nome,prioridade,vencimento\nBom,alta,2030-01-01\n,alta,\nPrioridade ruim,xablau,\nData ruim,alta,31/12/2030\nOutro bom,,\n\n   ,  ,  \n";
    let (ok, errs) = db.import_issues_csv(&pid, csv, false).unwrap();
    let got = names(&db, &pid);
    assert!(got.contains(&"Bom".to_string()) && got.contains(&"Outro bom".to_string()), "{got:?}");
    assert_eq!(ok, got.len(), "contador igual ao que entrou de fato");
    assert!(errs.iter().any(|e| e.contains("linha 3")), "nome vazio deve ser reportado na linha 3: {errs:?}");
    assert!(errs.iter().all(|e| e.starts_with("linha ")), "{errs:?}");
    // linhas totalmente vazias não viram erro nem item
    assert!(!errs.iter().any(|e| e.contains("linha 6") || e.contains("linha 7")), "{errs:?}");
}

#[test]
fn structural_errors_are_rejected_up_front() {
    let (db, pid) = setup();
    assert!(db.import_issues_csv(&pid, "", false).is_err(), "vazio");
    assert!(db.import_issues_csv(&pid, "prioridade\nalta\n", false).unwrap_err().contains("nome"), "sem coluna nome");
    assert!(db.import_issues_csv("nao-existe", "nome\nA\n", false).is_err(), "projeto inexistente");
    assert!(names(&db, &pid).is_empty());
    // só cabeçalho: nada a importar, sem erro
    assert_eq!(db.import_issues_csv(&pid, "nome\n", false).unwrap(), (0, vec![]));
}

#[test]
fn skip_existing_dedupes_against_db_and_within_the_file() {
    let (db, pid) = setup();
    db.create_issue(CreateIssueInput { project_id: pid.clone(), name: "Já existe".into(), ..Default::default() }).unwrap();
    let csv = "nome\nJÁ EXISTE\nNovo\nnovo\n  Novo  \nOutro\n";
    let (ok, errs) = db.import_issues_csv(&pid, csv, true).unwrap();
    assert_eq!((ok, errs.len()), (2, 0), "{errs:?}");
    assert_eq!(names(&db, &pid), ["Já existe", "Novo", "Outro"]);
    // sem skip_existing, duplicatas entram
    let (ok, _) = db.import_issues_csv(&pid, "nome\nNovo\nNovo\n", false).unwrap();
    assert_eq!(ok, 2);
}

#[test]
fn labels_state_and_dates_are_resolved() {
    let (db, pid) = setup();
    let csv = "nome,etiquetas,estado,inicio,vencimento\nA,\"bug; Urgente ;bug\",Em andamento,2030-01-01,2030-02-01\nB,Bug,,,\n";
    let (ok, errs) = db.import_issues_csv(&pid, csv, false).unwrap();
    assert_eq!(ok, 2, "{errs:?}");
    let all = db.list_issues(&IssueFilter { project_id: Some(pid.clone()), ..Default::default() }).unwrap();
    let a = all.iter().find(|i| i.name == "A").unwrap();
    let b = all.iter().find(|i| i.name == "B").unwrap();
    assert_eq!(a.state_name, "Em Andamento");
    assert_eq!((a.start_date.as_deref(), a.target_date.as_deref()), (Some("2030-01-01"), Some("2030-02-01")));
    // "bug" e "Bug" são a mesma etiqueta (sem duplicar), "Urgente" é criada uma vez
    assert_eq!(db.list_labels(&pid).unwrap().len(), 2, "{:?}", db.list_labels(&pid).unwrap().iter().map(|l| &l.name).collect::<Vec<_>>());
    assert_eq!(b.label_names.len(), 1);
    assert_eq!(a.label_names.len(), 2, "etiqueta repetida na mesma linha não duplica: {:?}", a.label_names);
}

#[test]
fn dates_accept_iso_and_brazilian_format_and_reject_the_rest() {
    let (db, pid) = setup();
    let csv = "nome,inicio,vencimento\nISO,2030-01-02,2030-03-04\nBR,01/02/2030,31/12/2030\nLixo,,amanhã\nImpossível,,31/02/2030\nSem,,\n";
    let (ok, errs) = db.import_issues_csv(&pid, csv, false).unwrap();
    assert_eq!(ok, 3, "{errs:?}");
    assert_eq!(errs.len(), 2, "{errs:?}");
    assert!(errs[0].starts_with("linha 4") && errs[0].contains("amanhã"), "{errs:?}");
    assert!(errs[1].starts_with("linha 5"), "{errs:?}");
    let all = db.list_issues(&IssueFilter { project_id: Some(pid), ..Default::default() }).unwrap();
    let d = |n: &str| { let i = all.iter().find(|i| i.name == n).unwrap(); (i.start_date.clone(), i.target_date.clone()) };
    assert_eq!(d("ISO"), (Some("2030-01-02".into()), Some("2030-03-04".into())));
    assert_eq!(d("BR"), (Some("2030-02-01".into()), Some("2030-12-31".into())), "DD/MM/AAAA vira ISO");
    assert_eq!(d("Sem"), (None, None));
    assert!(!all.iter().any(|i| i.name == "Lixo" || i.name == "Impossível"));
}
