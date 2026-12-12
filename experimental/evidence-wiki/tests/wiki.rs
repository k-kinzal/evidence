//! End to end: a small project with articles, a category, a term, a table source, and an
//! image, through `Wiki`, the check, the static site, and MCP.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::needless_pass_by_value
)]

use std::path::Path;

use evidence::format::EVID_SCHEMA_URL;
use evidence_wiki::html::{Mode, Site};
use evidence_wiki::{Wiki, check, export, mcp, search};
use serde_json::{Value, json};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn evid(body: &str) -> String {
    format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\n{body}")
}

fn fixture() -> (tempfile::TempDir, Wiki) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    write(
        root,
        ".evidence-wiki/wiki.toml",
        "home = \"home\"\n[check]\nterm_pages = 2\n",
    );
    write(
        root,
        "wiki/home.md",
        "# Home\n\nStart at [[Supply chain]] or [[SBOM]].\n",
    );
    write(
        root,
        "wiki/home.md.evid",
        &evid("id = \"home\"\n\n[meta]\ntitle = \"Home\"\n"),
    );
    write(
        root,
        "wiki/security/sbom.md",
        "# SBOM\n\nA **Software Bill of Materials** lists components. See [[Dependency Confusion]] and [[Missing page]].\n\n## Data\n\n![[vulns]]\n\n```mermaid\ngraph TD; A-->B\n```\n\nThe VEX format and CVE data matter.\n",
    );
    write(
        root,
        "wiki/security/sbom.md.evid",
        &evid(
            "id = \"security.sbom\"\n\n[[evidence]]\nid = \"data\"\nat = \"heading:## Data\"\nfrom = [\"vulns\"]\n\n[meta]\ntitle = \"SBOM\"\ntags = [\"supply-chain\"]\n\n[meta.wiki]\nkind = \"term\"\naliases = [\"Software Bill of Materials\"]\ncategories = [\"Supply chain\"]\n",
        ),
    );
    write(
        root,
        "wiki/security/confusion.md",
        "# Dependency confusion\n\nAttacks on package names. An SBOM helps; so does the **Software Bill of Materials** and VEX and CVE.\n\n![diagram](img/flow.png)\n",
    );
    write(
        root,
        "wiki/security/confusion.md.evid",
        &evid(
            "id = \"security.confusion\"\n\n[meta.wiki]\ncategories = [\"supply_chain\", \"Attacks\"]\n",
        ),
    );
    write(root, "wiki/security/img/flow.png", "not really a png");
    write(
        root,
        "wiki/categories/supply-chain.md",
        "# Supply chain\n\nPages about the software supply chain.\n\n- [[SBOM]]\n",
    );
    write(
        root,
        "wiki/categories/supply-chain.md.evid",
        &evid(
            "id = \"categories.supply-chain\"\n\n[meta]\ntitle = \"Supply chain\"\n\n[meta.wiki]\nkind = \"category\"\n",
        ),
    );
    write(root, "wiki/draft.md", "# Draft\n\nNo evidence file yet.\n");
    write(
        root,
        "sources/vulns.csv",
        "id,severity,score\nCVE-1,high,9.1\nCVE-2,low,2.0\nCVE-3,high,7.5\n",
    );
    write(
        root,
        "sources/vulns.csv.evid",
        &evid("id = \"vulns\"\n\n[meta]\ntitle = \"Vulnerabilities\"\n"),
    );
    write(root, "sources/unused.json", "[{\"a\": 1}]");
    write(root, "sources/unused.json.evid", &evid("id = \"unused\"\n"));
    let wiki = Wiki::open(root).unwrap();
    (dir, wiki)
}

#[test]
fn pages_names_links_and_categories() {
    let (_dir, w) = fixture();
    let id = |name: &str| w.resolve(name).map(|i| w.page(i).id.clone());
    assert_eq!(id("sbom").as_deref(), Some("security.sbom"));
    assert_eq!(
        id("software bill of materials").as_deref(),
        Some("security.sbom")
    );
    assert_eq!(
        id("Dependency_Confusion").as_deref(),
        Some("security.confusion")
    );
    assert_eq!(
        id("wiki/security/sbom.md").as_deref(),
        Some("security.sbom")
    );
    assert_eq!(id("Missing page"), None);

    let sbom = w.by_id("security.sbom").unwrap();
    let confusion = w.by_id("security.confusion").unwrap();
    let cat = w.by_id("categories.supply-chain").unwrap();
    assert_eq!(
        w.page(confusion).title,
        "Dependency confusion",
        "title from the first heading"
    );
    assert!(w.backlinks(sbom).contains(&w.by_id("home").unwrap()));
    assert!(w.backlinks(confusion).contains(&sbom));
    assert!(w.is_category(cat));
    let mut members = w.members(cat).to_vec();
    members.sort_unstable();
    let mut want = vec![sbom, confusion];
    want.sort_unstable();
    assert_eq!(members, want, "\"supply_chain\" names the same category");
    assert!(w.wanted_categories().contains_key("attacks"));
    assert_eq!(w.home(), w.by_id("home"));
    assert!(matches!(
        w.page(w.by_id("vulns").unwrap()).view,
        evidence_wiki::View::Table(_)
    ));
    assert_eq!(w.tags()["supply-chain"], vec![sbom]);
}

#[test]
fn search_and_grep() {
    let (_dir, w) = fixture();
    let hits = search::search(&w, "software bill", &search::Filter::default(), 10);
    assert_eq!(hits[0].id, "security.sbom", "{hits:?}");
    assert!(hits[0].matched.contains(&"alias"));
    let in_cat = search::search(
        &w,
        "package",
        &search::Filter {
            category: Some("Supply chain".into()),
            ..Default::default()
        },
        10,
    );
    assert_eq!(
        in_cat.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(),
        vec!["security.confusion"]
    );
    assert!(
        search::search(
            &w,
            "\"bill of\" nonexistentword",
            &search::Filter::default(),
            10
        )
        .is_empty()
    );
    let lines = search::grep(&w, "cve-[0-9]", true, &search::Filter::default(), 0, 10).unwrap();
    assert!(lines.iter().any(|l| l.id == "vulns" && l.line == 2));
}

#[test]
fn search_ranks_title_alias_metadata_and_body_matches() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    for (path, text, metadata) in [
        (
            "quartz-overview",
            "# Field guide\n\n## Quartz notes\n\n**Quartz** and quartz shards.\n",
            "id = 'featured'\n[meta]\ntitle = 'Quartz'\ndescription = 'Quartz varieties'\ntags = ['quartz']\n[meta.wiki]\naliases = ['Blue quartz']\ncategories = ['Quartz lab']\n",
        ),
        (
            "registry",
            "# Mineral registry\n\nAn index entry.\n",
            "id = 'quartz'\n",
        ),
        (
            "alias",
            "# Mineral index\n\nA separate index entry.\n",
            "id = 'alias-only'\n[meta.wiki]\naliases = ['Quartz']\n",
        ),
        (
            "quartz-path",
            "# Maps\n\nA route map.\n",
            "id = 'path-only'\n",
        ),
        (
            "sample",
            "# Rock sample\n\nThe sample contains **Quartz**  and quartz shards.\n",
            "id = 'body-only'\n",
        ),
    ] {
        write(root, &format!("wiki/{path}.md"), text);
        write(root, &format!("wiki/{path}.md.evid"), &evid(metadata));
    }
    let wiki = Wiki::open(root).unwrap();
    let hits = search::search(&wiki, "QUARTZ", &search::Filter::default(), 10);
    let expected = [
        (
            "featured",
            170.10,
            &[
                "title",
                "alias",
                "tag",
                "category",
                "description",
                "heading",
                "path",
                "text",
            ][..],
        ),
        ("quartz", 104.0, &["title", "path"]),
        ("alias-only", 95.0, &["alias"]),
        ("path-only", 4.0, &["path"]),
        ("body-only", 1.69, &["text"]),
    ];
    assert_eq!(hits.len(), expected.len(), "{hits:?}");
    for (hit, (id, score, matched)) in hits.iter().zip(expected) {
        assert_eq!(hit.id, id);
        assert!((hit.score - score).abs() < 1e-9, "{hit:?}");
        assert_eq!(hit.matched.as_slice(), matched);
    }
    let body_only = hits.last().unwrap();
    assert_eq!(body_only.line, Some(3));
    assert_eq!(
        body_only.snippet,
        "The sample contains Quartz and quartz shards."
    );
}

#[test]
fn check_reports_what_is_missing() {
    let (_dir, w) = fixture();
    let r = check::check(&w);
    assert_eq!(r.summary.pages, 6);
    assert_eq!(r.summary.articles, 2);
    assert_eq!(r.summary.categories, 1);
    assert_eq!(r.summary.terms, 1);
    assert_eq!(r.summary.sources, 2);
    let names = |v: &[check::Wanted]| v.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&r.wanted_pages), vec!["Missing page"]);
    assert_eq!(names(&r.wanted_categories), vec!["Attacks"]);
    assert_eq!(r.unpaired, vec!["wiki/draft.md"]);
    assert_eq!(r.outdated_categories.len(), 1);
    assert_eq!(r.outdated_categories[0].missing, vec!["security.confusion"]);
    assert!(r.unused_sources.iter().any(|s| s.id == "unused"));
    assert!(
        !r.unused_sources.iter().any(|s| s.id == "vulns"),
        "cited by a claim"
    );
    assert!(
        r.term_candidates.iter().any(|t| t.term == "VEX"),
        "{:?}",
        r.term_candidates
    );
    assert!(
        !r.term_candidates.iter().any(|t| t.term == "SBOM"),
        "SBOM has a page"
    );
    assert!(
        r.unlinked_mentions
            .iter()
            .any(|m| m.page == "security.confusion" && m.target == "security.sbom"),
        "{:?}",
        r.unlinked_mentions
    );
    assert!(r.uncited.iter().any(|p| p.id == "security.confusion"));
    let skills: Vec<&str> = r.actions.iter().map(|a| a.skill).collect();
    assert!(skills.contains(&"evidence-wiki-update-category"));
    assert!(skills.contains(&"evidence-wiki-page"));
    assert_eq!(
        r.summary.findings,
        r.actions.iter().map(|a| a.count).sum::<usize>()
    );
}

#[test]
fn wiki_health_reports_ambiguous_links_and_invalid_evidence_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    write(root, ".evidence-wiki/wiki.toml", "home = 'home'\n");
    write(
        root,
        "wiki/home.md",
        "# Home\n\n[[Shared name]] [Unwritten](not-written.md)\n",
    );
    write(root, "wiki/home.md.evid", &evid("id = 'home'\n"));
    for (id, body) in [("aim", "# Aim\n"), ("objective", "# Objective\n")] {
        write(root, &format!("wiki/{id}.md"), body);
        write(
            root,
            &format!("wiki/{id}.md.evid"),
            &evid(&format!(
                "id = '{id}'\n[meta.wiki]\naliases = ['Shared name']\n"
            )),
        );
    }
    write(root, "wiki/invalid.md", "# Invalid definition\n");
    write(root, "wiki/invalid.md.evid", "\"$schema\" =\n");
    write(root, "wiki/orphan.md", "# Standalone description\n");
    write(root, "wiki/orphan.md.evid", &evid("id = 'orphan'\n"));
    write(root, "wiki/private.md", "# Staff draft\n");
    write(
        root,
        "wiki/private.md.evid",
        &evid(
            r#"id = "private"

[[evidence]]
id = "review"
at = "lines:28"
from = ["orphan"]

[meta.wiki]
hidden = true
"#,
        ),
    );

    let wiki = Wiki::open(root).unwrap();
    let report = check::check(&wiki);
    assert_eq!(report.summary.pages, 4);
    assert_eq!(report.summary.articles, 4);
    let private = wiki.project().get("private").unwrap();
    assert_eq!(wiki.project().status(private).currency.as_str(), "broken");
    assert!(report.review.iter().all(|page| page.id != "private"));
    assert_eq!(report.ambiguous.len(), 1, "{report:?}");
    assert_eq!(report.ambiguous[0].name, "Shared name");
    assert_eq!(report.ambiguous[0].pages, ["aim", "objective"]);
    assert_eq!(report.wanted_pages.len(), 1, "{report:?}");
    assert_eq!(report.wanted_pages[0].name, "not-written.md");
    assert_eq!(report.wanted_pages[0].from, ["home"]);
    assert_eq!(report.problems.len(), 1, "{report:?}");
    assert_eq!(report.problems[0].code, "toml");
    assert_eq!(
        report.problems[0].file.as_deref(),
        Some("wiki/invalid.md.evid")
    );
    assert!(!report.problems[0].message.is_empty());
    for list in [&report.orphans, &report.uncategorized, &report.uncited] {
        assert!(list.iter().any(|entry| entry.id == "orphan"), "{list:?}");
        assert!(list.iter().all(|entry| entry.id != "home"), "{list:?}");
    }
}

#[test]
fn renders_pages() {
    let (_dir, w) = fixture();
    let site = Site {
        wiki: &w,
        mode: Mode::Static,
    };
    let sbom = site.page(w.by_id("security.sbom").unwrap());
    assert!(
        sbom.html.contains("href=\"../p/security.confusion.html\""),
        "wiki link"
    );
    assert!(sbom.html.contains("wikilink missing"), "missing link");
    assert!(sbom.html.contains("class=\"datagrid\""), "embedded table");
    assert!(
        sbom.html.contains("pre class=\"mermaid\"")
            && sbom
                .html
                .contains("src=\"../assets/vendor/mermaid-11.4.1/mermaid.min.js\"")
    );
    // Nothing is loaded from another origin, and the policy says so.
    assert!(sbom.html.contains("http-equiv=\"Content-Security-Policy\""));
    for attr in ["src=\"http", "src=\"//", "href=\"//"] {
        assert!(!sbom.html.contains(attr), "{attr}");
    }
    assert!(!sbom.html.contains("<link rel=\"stylesheet\" href=\"http"));
    assert!(
        sbom.html
            .contains("Also known as <b>Software Bill of Materials</b>")
    );
    // A wiki page: nothing about the files it is made of.
    assert!(!sbom.html.contains(".md.evid"), "no file paths");
    assert!(!sbom.html.contains("info/"), "no page information");
    // Categories at the end of the page.
    assert!(sbom.html.contains(
        "<div class=\"catlinks\"><a class=\"catlinks-label\" href=\"../categories.html\">Category</a><ul><li><a href=\"../p/categories.supply-chain.html\""
    ));
    // The evidence of each statement: the section, then what it rests on.
    assert!(
        sbom.html
            .contains("<h2 class=\"section-heading\" id=\"evidence\">Evidence</h2>")
    );
    assert!(
        sbom.html
            .contains("<span class=\"evidence-claim\">Data</span>")
    );
    assert!(
        sbom.html
            .contains("<p class=\"evidence-source\">— <a href=\"../p/vulns.html\">")
    );
    let sbom_id = w.by_id("security.sbom").unwrap();
    let history = site.history(sbom_id);
    assert!(history.html.contains("aria-current=\"page\">History</a>"));
    let confusion = site.page(w.by_id("security.confusion").unwrap());
    assert!(
        confusion
            .html
            .contains("src=\"../files/wiki/security/img/flow.png\"")
    );
    assert_eq!(confusion.files, vec!["wiki/security/img/flow.png"]);
    let cat = site.page(w.by_id("categories.supply-chain").unwrap());
    assert!(!cat.html.contains("card"), "members are a list of titles");
    assert!(
        cat.html
            .contains("Pages in this category <span class=\"count\">2</span>")
    );
    let vulns = w.by_id("vulns").unwrap();
    let table = site.page(vulns);
    // A source says which statements rest on it.
    assert!(table.html.contains("id=\"evidence-for\""));
    assert!(
        table
            .html
            .contains("<a href=\"../p/security.sbom.html#data\">Data</a>"),
        "the statements that rest on it"
    );
    assert!(table.html.contains("id=\"table-main\""));
    assert!(
        !table.html.contains("data-sql"),
        "no SQL in the static site"
    );
    let dynamic = Site {
        wiki: &w,
        mode: Mode::Dynamic,
    }
    .page(w.by_id("vulns").unwrap());
    assert!(dynamic.html.contains("data-sql=\"1\""));
    assert!(site.search_index().starts_with("window.WIKI_INDEX = ["));
}

#[test]
fn page_links_use_the_same_heading_fragments_as_the_rendered_article() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    write(
        root,
        "wiki/review.md",
        "---\ndescription: front-matter-only\n---\n# Review\n\n## Read *this* {#method .reviewed .details}\n\n## 確認\n\n## 確認\n\n## !!!\n",
    );
    write(root, "wiki/review.md.evid", &evid("id = 'review'\n"));
    write(
        root,
        "wiki/index.md",
        "# Index\n\n[[Review#method|Review method]] and [[Review#確認-1|Second check]].\n",
    );
    write(root, "wiki/index.md.evid", &evid("id = 'index'\n"));

    let wiki = Wiki::open(root).unwrap();
    let review = wiki.by_id("review").unwrap();
    let index = wiki.by_id("index").unwrap();
    assert_eq!(wiki.page(review).title, "Review");
    assert_eq!(
        wiki.page(review)
            .headings
            .iter()
            .map(|heading| (heading.anchor.as_str(), heading.line))
            .collect::<Vec<_>>(),
        [
            ("review", 4),
            ("method", 6),
            ("確認", 8),
            ("確認-1", 10),
            ("section", 12),
        ]
    );
    assert!(!wiki.page(review).plain.contains("front-matter-only"));

    let site = Site {
        wiki: &wiki,
        mode: Mode::Static,
    };
    let article = site.page(review).html;
    assert!(!article.contains("front-matter-only"));
    assert!(article.contains(r#"<h2 id="method" class="reviewed details">Read <em>this</em>"#));
    for fragment in ["method", "確認", "確認-1", "section"] {
        assert_eq!(article.matches(&format!(r#"id="{fragment}""#)).count(), 1);
        assert!(article.contains(&format!(r##"class="anchor" href="#{fragment}""##)));
    }
    let links = site.page(index).html;
    assert!(links.contains(r#"href="../p/review.html#method">Review method</a>"#));
    assert!(links.contains(r#"href="../p/review.html#確認-1">Second check</a>"#));
}

#[test]
fn renders_the_category_tree_and_empty_category_pages() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(root, "wiki/categories/protocols.md", "# Protocols\n");
    write(
        root,
        "wiki/categories/protocols.md.evid",
        &evid(
            r#"id = "categories.protocols"

[meta]
title = "Protocols"

[meta.wiki]
kind = "category"
categories = ["Supply chain"]
"#,
        ),
    );
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Static,
    };
    let parent = site.page(w.by_id("categories.supply-chain").unwrap()).html;
    assert!(parent.contains(r#"id="subcategories">Subcategories <span class="count">1</span>"#));
    let link = parent
        .find(r#"href="../p/categories.protocols.html""#)
        .unwrap();
    assert!(
        parent[link..]
            .split_once("</a>")
            .unwrap()
            .0
            .ends_with(">Protocols")
    );
    let child = site.page(w.by_id("categories.protocols").unwrap()).html;
    assert!(child.contains("No page names this category yet."));
    assert!(child.contains(r#"href="../p/categories.supply-chain.html""#));
    let tree = site.categories().html;
    let parent = tree
        .find(r#"href="p/categories.supply-chain.html""#)
        .unwrap();
    let child = tree.find(r#"href="p/categories.protocols.html""#).unwrap();
    assert!(child > parent, "{tree}");
    assert!(tree[parent..child].contains("<ul>"), "{tree}");
}

#[test]
fn links_images_and_charts_resolve_against_real_project_files() {
    let (dir, _) = fixture();
    let root = dir.path();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1"/></svg>"#;
    write(root, "wiki/icon.svg", svg);
    write(root, "wiki/diagram.svg", svg);
    write(
        root,
        "wiki/diagram.svg.evid",
        &evid("id = 'diagram'\n[meta]\ntitle = 'One square'\ndescription = 'Adopted <figures>'\n"),
    );
    write(
        root,
        "wiki/charts.md.evid",
        &evid("id = 'charts'\n[meta]\ntitle = 'Collection status'\n"),
    );
    write(
        root,
        "wiki/charts.md",
        r#"# Charts

[[SBOM#Data]] [[#Details]] [[Nowhere]] [relative](security/sbom.md#data)
[file](icon.svg) [unknown](unknown.md) [bad](javascript:alert(1)).
[Dispatch](mailto:editor@example.invalid "Send a note")
[Reference](https://example.invalid/writing "Editor's source")
<script>unsafe text</script>

A line break<br>followed by text.

![[icon.svg]]

![[diagram]]

![[SBOM]]

![[Unknown asset]]

## Details

Formula $x^2$.

    Indented <example> & text

~~~dot
digraph { A -> B }
~~~

~~~mermaid
graph TD; A-->B
~~~

~~~vega-lite
{"data":{"page":"vulns"},"mark":"bar"}
~~~

~~~vega-lite
{"data":{"page":"absent"},"mark":"point"}
~~~

~~~vega-lite
broken JSON
~~~
"#,
    );
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Static,
    };
    let page = site.page(w.by_id("charts").unwrap());
    for expected in [
        r#"href="../p/security.sbom.html#data""#,
        r##"href="#details""##,
        "wikilink missing",
        r#"<span class="wikilink missing">Unknown asset</span>"#,
        r#"<a href="mailto:editor@example.invalid" title="Send a note">Dispatch</a>"#,
        r#"<a class="external" href="https://example.invalid/writing" rel="noopener noreferrer" title="Editor&#39;s source">Reference</a>"#,
        r#"href="../files/wiki/icon.svg""#,
        r#"src="../files/wiki/icon.svg""#,
        r#"src="../files/wiki/diagram.svg""#,
        "&lt;script&gt;unsafe text&lt;/script&gt;",
        "<br>",
        "<pre><code>Indented &lt;example&gt; &amp; text",
        "<pre class=\"mermaid\">graph TD; A--&gt;B",
        "digraph { A -&gt; B }",
        "&quot;values&quot;",
        "&quot;id&quot;:&quot;CVE-1&quot;",
        "&quot;score&quot;:9.1",
        "vega-lite: no table page <code>absent</code>",
        "<code>broken JSON",
        "katex.min.css",
    ] {
        assert!(page.html.contains(expected), "{expected}\n{}", page.html);
    }
    assert!(!page.html.contains("javascript:"));
    assert_eq!(page.files, ["wiki/diagram.svg", "wiki/icon.svg"]);
    let image = site.page(w.by_id("diagram").unwrap());
    assert!(image.html.contains(r#"alt="One square""#));
    assert!(image.html.contains("Adopted &lt;figures&gt;"));
    assert_eq!(image.files, ["wiki/diagram.svg"]);
    assert_eq!(
        std::fs::read_to_string(root.join(&image.files[0])).unwrap(),
        svg
    );
}

#[test]
fn renders_markdown_tables_tasks_footnotes_and_alerts_with_the_default_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    write(root, "wiki/notes.md.evid", &evid("id = 'notes'\n"));
    write(
        root,
        "wiki/notes.md",
        r"---
title: Internal publication metadata
---

# Release status

## Checklist {#release-checklist}

~~Draft~~ Reviewed.[^release]

| Phase | Count |
| ----- | ----- |
| Proof | 2     |

- [x] Published
- [ ] Archived

> [!NOTE]
> Keep a copy of the evidence.

[^release]: Original release record.
",
    );
    let wiki = Wiki::open(root).unwrap();
    let config = wiki.config();
    assert_eq!(config.lang, "en");
    assert_eq!(config.pages_prefix(), "wiki/");
    assert_eq!(config.server.addr, "127.0.0.1:4000");
    assert_eq!(config.check.term_pages, 3);
    assert_eq!(config.check.mention_chars, 3);
    assert_eq!(config.check.limit, 50);
    let index = wiki.by_id("notes").unwrap();
    let html = Site {
        wiki: &wiki,
        mode: Mode::Static,
    }
    .page(index)
    .html;
    for expected in [
        r#"<h2 id="release-checklist">"#,
        "<del>Draft</del>",
        "<th>Phase</th><th>Count</th>",
        "<td>Proof</td><td>2</td>",
        r#"type="checkbox" checked="""#,
        r#"type="checkbox"/>"#,
        r#"<blockquote class="markdown-alert-note">"#,
        r##"<sup class="footnote-reference"><a href="#release">1</a></sup>"##,
        "Original release record.",
    ] {
        assert!(html.contains(expected), "{expected}\n{html}");
    }
    assert!(!html.contains("Internal publication metadata"));
    assert!(
        !wiki
            .page(index)
            .plain
            .contains("Internal publication metadata")
    );
}

#[test]
fn article_navigation_preserves_the_tabs_and_lists_two_heading_levels() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    for (id, text) in [
        ("single", "# Single\n\n## Only section\n\nSome text.\n"),
        (
            "nested",
            "# Nested\n\n## Main section\n\n### Details\n\n#### Example\n\nSome text.\n",
        ),
        (
            "first-level",
            "# First-level\n\n# Overview\n\n#### Too deep\n\n# Notes\n\n# First-level\n\nText.\n",
        ),
    ] {
        write(root, &format!("wiki/{id}.md"), text);
        write(
            root,
            &format!("wiki/{id}.md.evid"),
            &evid(&format!("id = '{id}'\n")),
        );
    }
    let wiki = Wiki::open(root).unwrap();
    let static_site = Site {
        wiki: &wiki,
        mode: Mode::Static,
    };
    let single = static_site.page(wiki.by_id("single").unwrap()).html;
    assert!(single.contains(r#"data-dynamic="false""#));
    assert!(single.contains(r#"class="layout has-toc is-page is-article""#));
    assert!(single.contains(r#"<div class="toc"></div>"#));
    assert!(single.contains(r#"href="../history/single.html""#));
    assert!(!single.contains(r#"href="../agents.html""#));

    let served = Site {
        wiki: &wiki,
        mode: Mode::Dynamic,
    };
    let nested = served.page(wiki.by_id("nested").unwrap()).html;
    assert!(nested.contains(r#"data-dynamic="true""#));
    assert!(nested.contains(r#"href="../agents.html">Agents</a>"#));
    assert!(nested.contains(r#"class="layout has-toc is-page is-article""#));
    assert!(!nested.contains(r#"<div class="toc"></div>"#));
    let (_, toc) = nested.split_once(r#"<nav class="toc""#).unwrap();
    let (toc, _) = toc.split_once("</nav>").unwrap();
    assert!(toc.contains(r##"<li class="toc-level-2"><a href="#main-section">Main section</a>"##));
    assert!(toc.contains(r##"<li class="toc-level-3"><a href="#details">Details</a>"##));
    assert!(!toc.contains(r##"href="#example""##));

    let first_level = served.page(wiki.by_id("first-level").unwrap()).html;
    let (_, toc) = first_level.split_once(r#"<nav class="toc""#).unwrap();
    let (toc, _) = toc.split_once("</nav>").unwrap();
    assert!(toc.contains(r##"<li class="toc-level-2"><a href="#overview">Overview</a>"##));
    assert!(toc.contains(r##"<li class="toc-level-2"><a href="#notes">Notes</a>"##));
    assert_eq!(toc.matches("<li ").count(), 2, "{toc}");

    let history = served.history(wiki.by_id("nested").unwrap()).html;
    assert!(history.contains(r#"class="layout has-toc is-page""#));
    assert!(history.contains(r#"<div class="toc"></div>"#));

    let categories = served.categories().html;
    assert!(categories.contains(r#"class="layout""#));
    assert!(categories.contains(r#"href="categories.html" aria-current="page">Categories</a>"#));
    assert!(categories.contains(r#"href="tags.html">Tags</a>"#));
}

#[test]
fn claim_markers_follow_the_last_paragraph_or_list_item_in_their_range() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(
        root,
        "wiki/ranges.md",
        "# Ranges\n\nFirst line\nsecond line.\n\nLast paragraph.\n\n- item\n- other\n",
    );
    write(
        root,
        "wiki/ranges.md.evid",
        &evid(
            r#"id = "ranges"

[[evidence]]
id = "section"
at = "lines:2-7"
from = ["vulns"]

[[evidence]]
id = "paragraph"
at = "lines:4"
from = ["vulns"]

[[evidence]]
id = "list"
at = "lines:9"
from = ["vulns"]

[[evidence]]
id = "missing"
at = "lines:99"
from = ["vulns"]
"#,
        ),
    );
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Static,
    };
    let html = site.page(w.by_id("ranges").unwrap()).html;
    for (prefix, n, end) in [
        ("Last paragraph.", 1, "</p>"),
        ("second line.", 2, "</p>"),
        ("<li>other", 3, "</li>"),
    ] {
        let start = html.find(prefix).unwrap();
        let block = html[start..].split_once(end).unwrap().0;
        assert!(block.contains(&format!(r#"id="cite-ref-{n}""#)), "{block}");
        assert!(block.contains(&format!(r##"href="#cite-note-{n}""##)));
    }
    assert!(html.contains(r#"id="cite-note-4""#));
    assert!(!html.contains("cite-ref-4"));
}

#[test]
fn builds_a_static_site() {
    let (dir, w) = fixture();
    let out = dir.path().join("_site");
    std::fs::write(
        dir.path().join(".evidence/config.toml"),
        "[store]\nencryption = false\n",
    )
    .unwrap();
    let built = export::build(&w, &out).unwrap();
    assert!(built.pages >= 10);
    for f in [
        "index.html",
        "p/security.sbom.html",
        "history/security.sbom.html",
        "search-index.js",
        "assets/wiki.js",
        "assets/wiki.css",
        "assets/vendor/mermaid-11.4.1/mermaid.min.js",
        "assets/vendor/katex-0.16.11/fonts/KaTeX_Main-Regular.woff2",
        "files/wiki/security/img/flow.png",
        "maintenance.html",
    ] {
        assert!(out.join(f).is_file(), "{f}");
    }
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        index.contains("href=\"p/categories.supply-chain.html\""),
        "home links from the root"
    );

    std::fs::remove_file(dir.path().join(".evidence/config.toml")).unwrap();
    export::build(&w, &out).unwrap();
    assert!(!out.join("files/wiki/security/img/flow.png").exists());
}

fn call(w: &Wiki, name: &str, args: Value) -> Value {
    let r = mcp::respond(w, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}})).unwrap();
    r["result"].clone()
}

#[test]
fn mcp_tools() {
    let (_dir, w) = fixture();
    let init = mcp::respond(&w, &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("wiki_overview")
    );
    assert!(
        mcp::respond(
            &w,
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .is_none()
    );
    let tools = mcp::respond(
        &w,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .unwrap();
    assert!(tools["result"]["tools"].as_array().unwrap().len() >= 10);

    let overview = call(&w, "wiki_overview", json!({}));
    assert_eq!(overview["structuredContent"]["home"]["id"], "home");

    let found = call(&w, "search", json!({"query": "SBOM"}));
    assert_eq!(found["structuredContent"]["hits"][0]["id"], "security.sbom");

    let page = call(
        &w,
        "read_page",
        json!({"page": "Software Bill of Materials", "section": "Data"}),
    );
    let text = page["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("id: security.sbom")
            && text.contains("## Data")
            && !text.contains("Bill of Materials** lists"),
        "{text}"
    );

    let links = call(&w, "links", json!({"page": "security.sbom"}));
    assert_eq!(
        links["structuredContent"]["missing"][0]["name"],
        "Missing page"
    );

    let q = call(
        &w,
        "query_table",
        json!({"pages": ["vulns"], "sql": "SELECT severity, count(*) AS n FROM t GROUP BY 1 ORDER BY 1"}),
    );
    assert_eq!(
        q["structuredContent"]["rows"],
        json!([["high", 2], ["low", 1]])
    );

    let ev = call(&w, "evidence", json!({"page": "SBOM"}));
    assert_eq!(
        ev["structuredContent"]["claims"][0]["sources"][0]["id"],
        "vulns"
    );

    let missing = call(&w, "read_page", json!({"page": "Nope nope"}));
    assert_eq!(missing["isError"], true);
    let draft = call(&w, "evidence", json!({"page": "draft"}));
    assert_eq!(draft["isError"], true);
    assert_eq!(
        draft["content"][0]["text"],
        "Error: no page `draft`; try `search`"
    );
    let unknown = call(&w, "unrecognized_tool", json!({}));
    assert_eq!(unknown["isError"], true);
    assert_eq!(
        unknown["content"][0]["text"],
        "Error: unknown tool `unrecognized_tool`"
    );
    let bad = mcp::respond(&w, &json!({"jsonrpc": "2.0", "id": 3, "method": "nope"})).unwrap();
    assert_eq!(bad["error"]["code"], -32601);
}

#[cfg(unix)]
#[test]
fn mcp_reports_adopted_productions_and_reads_pages_by_character_offsets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    evidence::Project::init(root).unwrap();
    let article = format!("{}\n終端\n", "境界".repeat(101));
    write(root, "wiki/original.md", &article);
    write(root, "wiki/original.md.evid", &evid("id = 'original'\n"));
    write(
        root,
        "wiki/generated.md.evid",
        &evid(
            r#"id = "generated"

[evidence]
from = ["original"]
by = "copy"

[commands.copy]
run = ["cp", "{input.original}", "{output}"]

[commands.copy.reproduce]
locate = { origin = "checked working source" }
"#,
        ),
    );
    let mut project = evidence::Project::open(root).unwrap();
    assert!(
        !project
            .update(&evidence::UpdateOptions::default())
            .unwrap()
            .has_failures()
    );
    let w = Wiki::open(root).unwrap();
    let result = call(&w, "evidence", json!({"page": "generated"}));
    let entries = result["structuredContent"]["productions"]
        .as_array()
        .unwrap();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry["name"], "copy");
    assert_eq!(entry["run"], json!(["cp", "{input.original}", "{output}"]));
    assert_eq!(entry["inputs"], json!(["original"]));
    assert_eq!(
        entry["locator"],
        json!({"origin": "checked working source"})
    );
    assert!(entry["last_success"].as_str().is_some());
    assert_eq!(entry["reasons"], json!([]));

    let first = call(
        &w,
        "read_page",
        json!({"page": "generated", "max_chars": 200}),
    );
    let text = first["content"][0]["text"].as_str().unwrap();
    let excerpt = text.split_once("\n---\n").unwrap().1;
    let (piece, continuation) = excerpt.split_once("\n\n--- ").unwrap();
    assert_eq!(piece, "境界".repeat(100));
    assert!(continuation.contains("cut at character 200 of 206; continue with offset=200"));
    let second = call(&w, "read_page", json!({"page": "generated", "offset": 200}));
    let text = second["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        text.split_once("\n---\n").unwrap().1.trim_end(),
        "境界\n終端"
    );
}

#[test]
fn mcp_lists_and_browses_pages_and_preserves_batch_response_order() {
    let (_dir, w) = fixture();
    let page = |offset| {
        call(
            &w,
            "list_pages",
            json!({"under": "wiki/security", "limit": 1, "offset": offset}),
        )["structuredContent"]
            .clone()
    };
    assert_eq!(page(0)["pages"][0]["id"], "security.confusion");
    assert_eq!(page(0)["total"], 2);
    assert_eq!(page(0)["next_offset"], 1);
    assert_eq!(page(1)["pages"][0]["id"], "security.sbom");
    assert_eq!(page(1)["next_offset"], Value::Null);
    assert_eq!(page(2)["pages"], json!([]));

    let listing = call(&w, "browse", json!({"path": "/wiki/"}));
    let listing = &listing["structuredContent"];
    assert_eq!(listing["path"], "wiki/");
    assert_eq!(
        listing["directories"],
        json!([{"path": "wiki/categories/", "pages": 1}, {"path": "wiki/security/", "pages": 2}])
    );
    assert!(
        listing["pages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "home")
    );
    let terms = call(&w, "list_pages", json!({"kind":"term"}));
    assert_eq!(terms["structuredContent"]["total"], 1);
    assert_eq!(
        terms["structuredContent"]["pages"][0]["id"],
        "security.sbom"
    );
    let categories = call(&w, "list_pages", json!({"kind":"category"}));
    assert_eq!(
        categories["structuredContent"]["pages"][0]["id"],
        "categories.supply-chain"
    );
    let invalid = call(&w, "list_pages", json!({"kind":"chapter"}));
    assert_eq!(invalid["isError"], true);
    assert!(
        invalid["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unknown kind `chapter`")
    );

    let incoming = call(&w, "links", json!({"page":"SBOM", "direction":"in"}));
    let incoming = &incoming["structuredContent"];
    assert!(
        incoming["incoming"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "home")
    );
    assert!(incoming.get("outgoing").is_none());
    let outgoing = call(
        &w,
        "links",
        json!({"page":"Supply chain", "direction":"out"}),
    );
    let outgoing = &outgoing["structuredContent"];
    assert_eq!(outgoing["outgoing"][0]["id"], "security.sbom");
    assert_eq!(outgoing["members"].as_array().unwrap().len(), 2);
    assert!(outgoing.get("incoming").is_none());

    let replies = mcp::respond_any(
        &w,
        &json!([
            {"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"resolve","arguments":{"name":"Software Bill of Materials"}}},
            {"jsonrpc":"2.0","method":"notifications/initialized"},
            {"jsonrpc":"2.0","id":"b","method":"tools/call","params":{"name":"maintenance"}}
        ]),
    )
    .unwrap();
    let replies = replies.as_array().unwrap();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["id"], "a");
    assert_eq!(
        replies[0]["result"]["structuredContent"]["ambiguous"],
        false
    );
    assert_eq!(
        replies[0]["result"]["structuredContent"]["pages"][0]["id"],
        "security.sbom"
    );
    assert_eq!(replies[1]["id"], "b");
    assert_eq!(
        replies[1]["result"]["structuredContent"],
        serde_json::to_value(check::check(&w)).unwrap()
    );
    assert!(mcp::respond_any(&w, &json!([{"method":"notifications/initialized"}])).is_none());
}

#[test]
fn mcp_reads_a_table_and_reports_matching_lines_with_their_context() {
    let (_dir, w) = fixture();
    let table = call(&w, "read_page", json!({"page":"vulns"}));
    let text = table["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("table: 3 rows × 3 columns"), "{text}");
    assert!(text.contains("CVE-3,high,7.5"), "{text}");
    let query = call(
        &w,
        "query_table",
        json!({"pages":"vulns","sql":"SELECT id FROM t ORDER BY score DESC LIMIT 1"}),
    );
    assert_eq!(query["structuredContent"]["rows"], json!([["CVE-1"]]));

    let found = call(
        &w,
        "grep",
        json!({"pattern":"^The VEX", "regex":true, "kind":"term", "context":1}),
    );
    let found = &found["structuredContent"];
    assert_eq!(found["count"], 1);
    assert_eq!(found["lines"][0]["id"], "security.sbom");
    assert_eq!(
        found["lines"][0]["text"],
        "The VEX format and CVE data matter."
    );
    let line = found["lines"][0]["line"].as_u64().unwrap();
    assert_eq!(found["lines"][0]["context"], json!([[line - 1, ""]]));
    let missing_section = call(&w, "read_page", json!({"page":"SBOM","section":"absent"}));
    assert!(
        missing_section["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("(no section `absent`; see the outline)")
    );
    let similar = call(&w, "read_page", json!({"page":"lists components"}));
    assert_eq!(similar["isError"], true);
    assert!(
        similar["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Similar: security.sbom (SBOM)")
    );
}

#[test]
fn rendered_claim_quotes_escape_markup_and_report_actual_pin_history() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(
        root,
        "wiki/notes.md",
        "# Notes\n\n## Findings\n\n1. **Supported change** & [[SBOM|the catalogue]].\n\n> See [the explanation](https://example.invalid).\n\n```text\nignore this code\n```\n",
    );
    write(root, "wiki/notes.md.evid", &evid("id = 'notes'\n"));
    write(
        root,
        "wiki/report.md",
        "# Report\n\n## Claim\n\nThe catalogue has a change.\n",
    );
    write(
        root,
        "wiki/report.md.evid",
        &evid(
            r#"id = "report"

[[evidence]]
id = "claim"
at = "heading:## Claim"
from = [{ ref = "notes", at = "heading:## Findings" }]
note = "Reviewed <carefully>"
"#,
        ),
    );
    let mut project = evidence::Project::open(root).unwrap();
    let pinned = project
        .pin(&evidence::PinOptions {
            targets: vec!["report".into()],
            by: Some("reviewer <Ada>".into()),
            ..evidence::PinOptions::default()
        })
        .unwrap();
    assert!(pinned.recorded, "{pinned:?}");
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Dynamic,
    };
    let report = w.by_id("report").unwrap();
    let rendered = site.page(report).html;
    assert!(rendered.contains("Checked on <time"), "{rendered}");
    assert!(
        rendered.contains(r#"href="../p/notes.html#findings""#),
        "{rendered}"
    );
    assert!(
        rendered.contains("Supported change &amp; the catalogue. See the explanation."),
        "{rendered}"
    );
    assert!(
        rendered.contains("Reviewed &lt;carefully&gt;"),
        "{rendered}"
    );
    assert!(!rendered.contains("ignore this code"));
    let notes = site.page(w.by_id("notes").unwrap()).html;
    assert!(
        notes.contains(r#"href="../p/report.html#claim""#),
        "{notes}"
    );
    assert!(notes.contains("(from § Findings)"));
    let history = site.history(report).html;
    assert!(history.contains("Checked against the sources"), "{history}");
    assert!(history.contains("<code>sha256:"), "{history}");

    let notes_path = root.join("wiki/notes.md");
    let updated = std::fs::read_to_string(&notes_path)
        .unwrap()
        .replace("Supported change", "Changed finding");
    std::fs::write(&notes_path, updated).unwrap();
    let stale = Wiki::open(root).unwrap();
    let stale_html = Site {
        wiki: &stale,
        mode: Mode::Dynamic,
    }
    .page(stale.by_id("report").unwrap())
    .html;
    assert!(
        stale_html.contains("Changed since it was checked on "),
        "{stale_html}"
    );
    assert!(
        stale_html.contains("Changed finding &amp; the catalogue."),
        "{stale_html}"
    );
    assert!(
        stale_html.contains("reference reference-warning"),
        "{stale_html}"
    );

    std::fs::remove_file(root.join("wiki/notes.md.evid")).unwrap();
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Dynamic,
    };
    let html = site.page(w.by_id("report").unwrap()).html;
    assert!(html.contains("The source cannot be found"), "{html}");
    assert!(html.contains(r#"notes <span class="status status-error">not found</span>"#));
}

#[test]
fn rendered_pages_distinguish_a_due_production_from_a_manually_edited_subject() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(root, "wiki/input.txt", "Produced text\n");
    for (id, schedule) in [
        ("scheduled", "[commands.collect.refresh]\ninterval = '1h'\n"),
        ("manual-edit", ""),
    ] {
        write(
            root,
            &format!("wiki/{id}.txt.evid"),
            &evid(&format!(
                r#"id = "{id}"

[evidence]
by = "collect"

[commands.collect]
run = ["cat", "input.txt"]
stdout = true

{schedule}"#
            )),
        );
    }
    let mut project = evidence::Project::open(root)
        .unwrap()
        .at("2000-01-01T00:00:00Z".parse().unwrap());
    let result = project
        .update(&evidence::UpdateOptions {
            targets: vec!["scheduled".into(), "manual-edit".into()],
            ..evidence::UpdateOptions::default()
        })
        .unwrap();
    assert_eq!(result.runs.len(), 2);
    assert!(!result.has_failures(), "{result:?}");
    write(root, "wiki/manual-edit.txt", "Hand-edited text\n");
    let wiki = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &wiki,
        mode: Mode::Dynamic,
    };
    let scheduled = site.page(wiki.by_id("scheduled").unwrap()).html;
    assert!(
        scheduled.contains("A production of this page is due to run again."),
        "{scheduled}"
    );
    assert!(scheduled.contains("Produced text"), "{scheduled}");
    let edited = site.page(wiki.by_id("manual-edit").unwrap()).html;
    assert!(
        edited.contains("This page was edited by hand after its production wrote it."),
        "{edited}"
    );
    assert!(edited.contains("Hand-edited text"), "{edited}");
}

#[test]
fn rendered_evidence_quotes_only_the_selected_passages() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(
        root,
        "wiki/lines.txt",
        "outside the line range\nSelected line one.\nSelected <two>.\nafter the line range\n",
    );
    write(root, "wiki/lines.txt.evid", &evid("id = 'lines'\n"));
    write(
        root,
        "wiki/marker.md",
        "# Source\n\noutside the marker\n<!-- span:extract -->\n12. The **selected** marker contains [text](https://example.invalid).\n\n| omitted table |\n\n![omitted image](image.png)\n\n~~~text\nomitted code\n~~~\n<!-- /span:extract -->\n",
    );
    write(root, "wiki/marker.md.evid", &evid("id = 'marker'\n"));
    write(
        root,
        "wiki/facts.txt",
        r#"{"exclude":"excluded JSON property","sample":{"value":31415}}"#,
    );
    write(
        root,
        "wiki/facts.evid",
        &evid("id = 'facts'\nsubject = 'facts.txt'\nformat = 'json'\n"),
    );
    write(
        root,
        "wiki/report.md",
        "# Report\n\nThe result is documented.\n",
    );
    write(
        root,
        "wiki/report.md.evid",
        &evid(
            r"id = 'report'

[[evidence]]
id = 'result'
at = 'lines:3'
from = [
    { ref = 'lines', at = 'lines:2-3' },
    { ref = 'marker', at = 'marker:extract' },
    { ref = 'facts', at = 'json:/sample/value' },
]
",
        ),
    );
    let wiki = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &wiki,
        mode: Mode::Dynamic,
    };
    let html = site.page(wiki.by_id("report").unwrap()).html;
    assert!(html.contains(r#"class="evidence-claim">result</span>"#));
    assert!(html.contains("Not checked yet</span>"), "{html}");
    assert!(html.contains("</a>, lines 2-3</p>"));
    for passage in [
        "Selected line one. Selected &lt;two&gt;.",
        "The selected marker contains text.",
        "31415",
    ] {
        assert!(
            html.contains(&format!(
                r#"<blockquote class="evidence-quote">{passage}</blockquote>"#
            )),
            "missing quote {passage:?} in {html}"
        );
    }
    for excluded in [
        "outside the line range",
        "after the line range",
        "outside the marker",
        "omitted table",
        "omitted image",
        "omitted code",
        "excluded JSON property",
    ] {
        assert!(!html.contains(excluded), "unexpected quote {excluded:?}");
    }
}

#[test]
fn history_renders_real_changed_unchanged_and_failed_production_attempts() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(root, "wiki/source.txt", "Collected from source\n");
    write(
        root,
        "wiki/generated.txt.evid",
        &evid(
            r#"id = "generated"

[evidence]
by = "collect"

[commands.collect]
run = ["cat", "source.txt"]
stdout = true
"#,
        ),
    );
    let opts = evidence::UpdateOptions {
        targets: vec!["generated".into()],
        force: true,
        ..evidence::UpdateOptions::default()
    };
    for (date, status) in [
        ("2026-05-10T01:00:00Z", evidence::state::RunStatus::Changed),
        (
            "2026-05-11T01:00:00Z",
            evidence::state::RunStatus::Unchanged,
        ),
        ("2026-05-12T01:00:00Z", evidence::state::RunStatus::Failed),
    ] {
        if status == evidence::state::RunStatus::Failed {
            std::fs::remove_file(root.join("wiki/source.txt")).unwrap();
        }
        let mut project = evidence::Project::open(root)
            .unwrap()
            .at(date.parse().unwrap());
        let report = project.update(&opts).unwrap();
        assert_eq!(report.runs.len(), 1);
        assert_eq!(report.runs[0].status, Some(status), "{report:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("wiki/generated.txt")).unwrap(),
            "Collected from source\n"
        );
    }
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Dynamic,
    };
    let page = w.by_id("generated").unwrap();
    let history = site.history(page).html;
    assert!(history.contains("Updated from its sources"), "{history}");
    let day11 = history.find(r#"datetime="2026-05-11T01:00:00Z""#).unwrap();
    let day10 = history.find(r#"datetime="2026-05-10T01:00:00Z""#).unwrap();
    assert!(day11 < day10, "{history}");
    let view = site.page(page).html;
    assert!(view.contains("Collected from source"), "{view}");
    assert!(view.contains("source.txt"), "{view}");
}

#[test]
fn renders_text_directories_binary_and_missing_subjects_with_their_downloads() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(root, ".evidence-wiki/wiki.toml", "");
    write(root, "files/transcript.txt", "Line <&>\n");
    write(
        root,
        "files/transcript.txt.evid",
        &evid("id = 'transcript'\n"),
    );
    write(root, "files/bundle/read me.txt", "Bundle contents\n");
    write(root, "files/bundle/sub/nested.txt", "Nested file\n");
    write(
        root,
        "files/bundle.evid",
        &evid("id = 'bundle'\nformat = 'directory'\n"),
    );
    std::fs::write(root.join("files/report.bin"), [0; 2048]).unwrap();
    write(
        root,
        "files/report.bin.evid",
        &evid("id = 'binary-report'\n"),
    );
    let size_cases = [
        ("small", 1023, "1023 bytes"),
        ("kib", 1024, "1.0 KB"),
        ("mib", 1024 * 1024, "1.0 MB"),
    ];
    for (id, size, _) in size_cases {
        std::fs::File::create(root.join(format!("files/{id}.bin")))
            .unwrap()
            .set_len(size)
            .unwrap();
        write(
            root,
            &format!("files/{id}.bin.evid"),
            &evid(&format!("id = '{id}'\n")),
        );
    }
    write(root, "files/missing.txt.evid", &evid("id = 'missing'\n"));
    write(root, "files/invalid.json", "{ invalid JSON");
    write(root, "files/invalid.json.evid", &evid("id = 'invalid'\n"));
    let w = Wiki::open(root).unwrap();
    let site = Site {
        wiki: &w,
        mode: Mode::Static,
    };
    let render = |id| site.page(w.by_id(id).unwrap());
    assert!(
        site.home()
            .html
            .contains("Every page is a file of the project")
    );
    assert!(render("transcript").html.contains("Line &lt;&amp;&gt;"));
    let bundle = render("bundle");
    assert_eq!(bundle.files, ["files/bundle/read me.txt"]);
    assert!(bundle.html.contains("../files/files/bundle/read%20me.txt"));
    assert!(bundle.html.contains("<li>sub/</li>"));
    let binary = render("binary-report");
    assert_eq!(binary.files, ["files/report.bin"]);
    assert!(binary.html.contains("2.0 KB"));
    assert!(
        binary
            .html
            .contains(r#"href="../files/files/report.bin">Download it"#)
    );
    for (id, _, label) in size_cases {
        let page = render(id);
        assert_eq!(page.files, [format!("files/{id}.bin")]);
        assert!(page.html.contains(label), "{id}: {label}");
        assert!(page.html.contains(&format!("../files/files/{id}.bin")));
    }
    assert!(
        render("missing")
            .html
            .contains("The file of this page does not exist.")
    );
    assert!(
        render("invalid")
            .html
            .contains("reading files/invalid.json as json")
    );
    for (id, body) in [
        ("bundle", "(a directory; use `browse`)"),
        ("binary-report", "(binary or too large to show)"),
        ("missing", "(the file does not exist)"),
        ("invalid", "(cannot read as a table:"),
    ] {
        let page = call(&w, "read_page", json!({"page": id}));
        assert!(
            page["content"][0]["text"].as_str().unwrap().contains(body),
            "{page}"
        );
    }
}

#[test]
fn new_pages_and_init() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let written = evidence_wiki::scaffold::init(
        &root,
        &evidence_wiki::scaffold::InitOptions {
            pages: "wiki".into(),
            skills: true,
        },
    )
    .unwrap();
    assert!(
        written
            .written
            .iter()
            .any(|f| f == ".claude/skills/evidence-wiki/SKILL.md")
    );
    assert!(
        written
            .written
            .iter()
            .any(|f| f == ".claude/skills/evidence-wiki-update-category/SKILL.md")
    );
    let created = evidence_wiki::scaffold::new_page(
        &root,
        &evidence_wiki::scaffold::NewPage {
            path: "wiki/terms/vex.md".into(),
            title: "VEX".into(),
            kind: Some(evidence_wiki::PageKind::Term),
            aliases: vec!["Vulnerability Exploitability eXchange".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(created.id, "terms.vex");
    let w = Wiki::open(&root).unwrap();
    assert_eq!(w.home(), w.by_id("home"));
    let vex = w.resolve("vulnerability exploitability exchange").unwrap();
    assert_eq!(w.page(vex).kind, evidence_wiki::PageKind::Term);
    assert!(
        w.project().problems().is_empty(),
        "{:?}",
        w.project().problems()
    );
    assert!(
        evidence_wiki::scaffold::new_page(
            &root,
            &evidence_wiki::scaffold::NewPage {
                path: "wiki/terms/vex.md".into(),
                title: "VEX".into(),
                ..Default::default()
            },
        )
        .is_err()
    );
}

#[test]
fn companion_files_exclude_metadata_extensions_in_every_path_component() {
    let (dir, wiki) = fixture();
    for rel in ["wiki/notes.EvId", "wiki/data.EvId/index.txt"] {
        write(dir.path(), rel, "metadata");
        assert!(wiki.servable_file(rel).is_none(), "{rel}");
    }
    write(dir.path(), "wiki/notes.evid.txt", "public notes");
    assert!(wiki.servable_file("wiki/notes.evid.txt").is_some());
}

#[test]
fn review_keeps_each_pages_currency_and_the_published_json_field() {
    let (dir, _) = fixture();
    let root = dir.path();
    write(root, "wiki/broken.md", "# Broken\n");
    write(
        root,
        "wiki/broken.md.evid",
        &evid("id = 'broken'\n[evidence]\nat = 'lines:8'\nfrom = 'vulns'\n"),
    );
    let wiki = Wiki::open(root).unwrap();
    let report = check::check(&wiki);
    let page = |id: &str| {
        report
            .review
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.currency)
    };
    assert_eq!(page("broken"), Some(evidence::Currency::Broken));
    assert_eq!(page("security.sbom"), Some(evidence::Currency::Stale));
    assert_eq!(page("home"), None);
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["stale"], serde_json::to_value(report.review).unwrap());
    assert!(json.get("review").is_none());
}
