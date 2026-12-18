//! P1b final offline gates. No device access and no Python runtime.
use crate::interface::{InterfaceFile, Failure, Res, PAGE_COUNT, rd16};
use std::ops::Range;
fn reject<T>(s: impl Into<String>)->Res<T>{Err(Failure::Refused(s.into()))}
const CHANGED:[usize;7]=[1,2,3,18,19,21,22];
fn in_ranges(i:usize, ranges:&[Range<usize>])->bool {ranges.iter().any(|r|r.contains(&i))}
fn push(r:&mut Vec<Range<usize>>,start:usize,end:usize,len:usize)->Res<()> {
    if start>end || end>len {return reject(format!("invalid allowed range {}..{}",start,end));}
    if start<end {r.push(start..end);} Ok(())
}
/// Scan display records conservatively for known icon references.
/// Unknown record types are NOT interpreted. The separate byte gate protects their bytes.
fn references(f:&InterfaceFile,page:usize)->Res<Vec<usize>>{
    let mut ids=Vec::new();
    for r in f.display_records(page)? {
        let b=f.bytes();let o=r.offset;
        match (r.rtype,r.length) {
            (3,14)=>{let first=rd16(b,o+6);let last=rd16(b,o+8);
                if last==0xffff {ids.push(first);} else if last>=first && last-first<128 {ids.extend(first..=last);} else {return reject(format!("page {} invalid icon range",page));}}
            (4,14)=>{let first=rd16(b,o+10);if first+8<f.icon_count(){ids.extend(first..=first+8);}}
            (6,9)=>{let first=rd16(b,o+4);if first+13<f.icon_count(){ids.extend(first..=first+13);}}
            (11,19)=>{ids.push(rd16(b,o+6));ids.push(rd16(b,o+17));}
            _=>{}
        }
    }
    for t in f.touch_records(page)? {if t.length==16 && (t.rtype&0x3fff)==1 {
        for k in [5usize,6usize] {let id=rd16(f.bytes(),t.offset+k*2);if id!=0xffff{ids.push(id);}}
    }}
    ids.retain(|id| *id != 0xFFFF);ids.sort_unstable();ids.dedup();Ok(ids)
}
/// Protect art used by any unchanged page, even if its descriptor is unchanged.
/// A changed descriptor for an icon referenced by an unchanged page is always refused.
pub fn icon_art_gate(base:&InterfaceFile,candidate:&InterfaceFile)->Res<usize>{
    if base.icon_count()!=candidate.icon_count(){return reject("icon count changed");}
    let mut protected=Vec::new();
    for page in 0..PAGE_COUNT {if CHANGED.contains(&page){continue;}
        protected.extend(references(base,page)?);protected.extend(references(candidate,page)?);
    }
    protected.sort_unstable();protected.dedup();
    for id in &protected {
        if *id>=base.icon_count(){return reject(format!("protected icon {} out of range",id));}
        for bank in 0..2 {
            let a=base.icon(*id,bank)?;let b=candidate.icon(*id,bank)?;
            if a!=b {return reject(format!("protected icon {} bank {} descriptor changed",id,bank));}
            let r=a.byte_range();
            if r.end>base.bytes().len() || r.end>candidate.bytes().len(){return reject("protected art range out of bounds");}
            if base.bytes()[r.clone()]!=candidate.bytes()[r]{return reject(format!("protected icon {} bank {} art changed",id,bank));}
        }
    }
    for page in 0..PAGE_COUNT {if CHANGED.contains(&page){continue;}
        let a=base.background(page)?;let b=candidate.background(page)?;
        if a!=b{return reject(format!("protected background {} descriptor changed",page));}
        let r=a.address..a.address+a.size;
        if r.end>base.bytes().len() || r.end>candidate.bytes().len(){return reject("protected background range out of bounds");}
        if base.bytes()[r.clone()]!=candidate.bytes()[r]{return reject(format!("protected background {} art changed",page));}
    }
    Ok(protected.len())
}
/// Reject any byte changed outside the known structural and art regions.
/// New art can only be appended after the original project end and before 0x04000000.
/// Existing icon art may change ONLY when its descriptor changes and it is not protected.
pub fn byte_range_gate(base:&InterfaceFile,candidate:&InterfaceFile)->Res<usize>{
    let a=base.bytes();let b=candidate.bytes();
    if a.len()!=b.len(){return reject("file size changed");}
    let mut allowed=Vec::new();
    let po=base.profile().project_size_offset;
    push(&mut allowed,po,po+4,a.len())?;
    let old_end=base.project_end();let new_end=candidate.project_end();
    if new_end<old_end || new_end>0x0400_0000{return reject("project end outside allowed append region");}
    // R4 itself appended art after the STOCK project end; Golden B re-appends from the same point.
    // Stock end is read from the untouched stock header copy (LTSCAN R2: 0x05B10174 = 0x00A355EC).
    const STOCK_COPY: usize = 0x05B1_0000;
    let mut append_start = old_end;
    if a.len() >= STOCK_COPY + po + 4 {
        let rd = |x: &[u8]| u32::from_le_bytes([x[STOCK_COPY+po], x[STOCK_COPY+po+1], x[STOCK_COPY+po+2], x[STOCK_COPY+po+3]]) as usize;
        let (sa, sb) = (rd(a), rd(b));
        if sa != sb || sa == 0 || sa > old_end { return reject(format!("stock project end mismatch 0x{:08X}/0x{:08X}", sa, sb)); }
        append_start = sa;
    }
    push(&mut allowed, append_start, new_end, a.len())?;
    for p in CHANGED {
        let (ad,at)=base.page_ranges(p)?;let (bd,bt)=candidate.page_ranges(p)?;
        if ad!=bd || at!=bt {return reject(format!("page {} record ranges moved",p));}
        push(&mut allowed,ad.start,ad.end,a.len())?;
        if [1,2,3,22].contains(&p){push(&mut allowed,at.start,at.end,a.len())?;}
        let x=base.background_table()+p*12;
        push(&mut allowed,x,x+12,a.len())?;
    }
    // Page table is never allowed to change in this pinned build.
    let pt=base.page_table();
    if a[pt..pt+PAGE_COUNT*12]!=b[pt..pt+PAGE_COUNT*12]{return reject("page table changed");}
    // Descriptor changes are permitted only when no unchanged page references the icon.
    let mut protected=Vec::new();
    for p in 0..PAGE_COUNT {if !CHANGED.contains(&p){protected.extend(references(base,p)?);protected.extend(references(candidate,p)?);}}
    for id in 0..base.icon_count(){
        for bank in 0..2 {
            let o=base.descriptor_offset(id,bank);
            if a[o..o+12]!=b[o..o+12] {
                if protected.contains(&id){return reject(format!("protected descriptor {} changed",id));}
                push(&mut allowed,o,o+12,a.len())?;
            }
        }
    }
    // Existing art may be rewritten only for icons not referenced by an unchanged page.
    for id in 0..base.icon_count() {
        if protected.contains(&id) { continue; }
        for bank in 0..2 {
            let old=base.icon(id,bank)?;
            let new=candidate.icon(id,bank)?;
            if old!=new {
                let r=old.byte_range();
                push(&mut allowed,r.start,r.end,a.len())?;
                let r=new.byte_range();
                push(&mut allowed,r.start,r.end,a.len())?;
            }
        }
    }
    for page in CHANGED {
        let old=base.background(page)?;
        let new=candidate.background(page)?;
        if old!=new {
            let r=old.address..old.address+old.size;
            push(&mut allowed,r.start,r.end,a.len())?;
            let r=new.address..new.address+new.size;
            push(&mut allowed,r.start,r.end,a.len())?;
        }
    }
    // The wallpaper slot is intentionally rewritten by the Home builder.
        const WALLPAPER_START: usize = 0x0418_0000;
    const WALLPAPER_END: usize = WALLPAPER_START + 0x60000;

    if a.len() >= WALLPAPER_END && b.len() >= WALLPAPER_END {
        push(&mut allowed, WALLPAPER_START, WALLPAPER_END, a.len())?;
    } else if a.len() <= WALLPAPER_START && b.len() <= WALLPAPER_START {
        // Synthetic images have no wallpaper slot.
    } else {
        return reject("wallpaper slot is incomplete or differs between images");
    }
    allowed.sort_by_key(|r|r.start);
    let mut merged:Vec<Range<usize>>=Vec::new();
    for r in allowed {if let Some(last)=merged.last_mut(){if r.start<=last.end{last.end=last.end.max(r.end);continue;}} merged.push(r);}
    let mut changed=0usize;
    let mut ri=0usize;
    for i in 0..a.len(){if a[i]!=b[i]{
        changed+=1;
        while ri<merged.len() && merged[ri].end<=i {ri+=1;}
        if ri==merged.len() || !merged[ri].contains(&i){return reject(format!("unexpected byte change at 0x{:08X}",i));}
    }}
    Ok(changed)
}
/// One offline Golden B acceptance entrypoint. Structural gate is P1b R2.
pub fn golden_b_gate(r4:&InterfaceFile,golden:&InterfaceFile)->Res<Vec<String>>{
    let mut lines=crate::p1b::structural_gate(r4,golden)?;
    let icons=icon_art_gate(r4,golden)?;
    lines.push(format!("PASS protected icons {}",icons));
    let changed=byte_range_gate(r4,golden)?;
    lines.push(format!("PASS allowed byte differences {}",changed));
    Ok(lines)
}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn range_gate_is_exact(){assert!(in_ranges(3,&[2..4]));assert!(!in_ranges(4,&[2..4]));}
 #[test] fn equal_synthetic_images_pass_art_and_byte_gates(){
  let a=InterfaceFile::open_with(crate::synthetic::image(),crate::synthetic::profile()).unwrap();
  let b=InterfaceFile::open_with(crate::synthetic::image(),crate::synthetic::profile()).unwrap();
  assert!(icon_art_gate(&a,&b).is_ok());assert_eq!(byte_range_gate(&a,&b).unwrap(),0);
 }
}
