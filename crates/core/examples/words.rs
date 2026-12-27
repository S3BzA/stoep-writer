use scrypted_core::proof::Speller;
fn main(){ let s=Speller::new(); let t=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
 let c:Vec<char>=t.chars().collect(); let none=Default::default();
 for i in s.check(&t,&none){ print!("{} ", c[i.start..i.end].iter().collect::<String>()); } println!(); }
