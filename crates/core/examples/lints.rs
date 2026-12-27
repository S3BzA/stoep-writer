use harper_core::{Dialect, Document, linting::*, spell::FstDictionary};
fn main(){ let mut g=LintGroup::new_curated(FstDictionary::curated(), Dialect::British);
 for t in ["He could of been a doctor.","I should of known.","She could of gone.","Their is a storm coming tonight.","Your going to regret this.","Its a cold day.","He don't know.","She walk to school every day.","I seen him yesterday.","They was late.","We should of went home.", "The dog wagged it's tail.", "He was more taller than me.","Whose there?","Thandi and me went home.","Then she layed down.","I am use to it.","a apple fell","He ran , then fell.","The the end"] {
  println!("{t}"); let mut r=g.lint(&Document::new_plain_english_curated(t)); r.sort_by_key(|l|l.priority);
  for (n,ls) in g.organized_lints(&Document::new_plain_english_curated(t)) { for l in ls { println!("    {n}: {:?} {} {:?}",l.lint_kind,l.message,l.suggestions.first().map(|s|s.to_string())); } } } }
