//! P1b: Rust-only structural gate and layout edits for a pinned merged screen image.
//! No device transport, no Python dependency. The gate is deliberately conservative.
use crate::interface::{InterfaceFile, Failure, Res, PAGE_COUNT, rd16};
use crate::units::{Brick, check, touch_rect};

fn deny<T>(s: impl Into<String>) -> Res<T> { Err(Failure::Refused(s.into())) }

/// Set Page 22's 16 button rectangles from a 12-unit layout. Unused cells stay hidden.
/// This must be called on the pre-probe, pinned candidate with exactly 19 touch records.
/// The original 16 button codes are checked before changing any rectangle.
pub fn apply_page22_width(f: &mut InterfaceFile, rows: usize, bricks: &[Brick]) -> Res<usize> {
    check(rows, bricks)?;
    let recs = f.touch_records(22)?;
    if recs.len() != 19 { return deny(format!("Page 22: expected 19 touch records, got {}", recs.len())); }
    let mut desired = [[0usize;4];16];
    let mut occupied = [false;16];
    for b in bricks {
        let p = b.open_deck_position();
        if p >= 16 || occupied[p] || p != b.btn {
            return deny(format!("Page 22: ambiguous OpenDeck position {} for button {}", p,b.btn));
        }
        occupied[p]=true;
        desired[p]=touch_rect(b,rows);
    }
    let mut edits=Vec::new();
    for (i,r) in recs.iter().take(16).enumerate() {
        if r.length != 16 || (r.rtype & 0x3fff) != 1 { return deny(format!("Page 22 touch {} type/length unexpected",i)); }
        let code=rd16(f.bytes(),r.offset+8);
        if code != 0x40-i { return deny(format!("Page 22 touch {} code {:X}, expected {:X}",i,code,0x40-i)); }
        for k in 0..4 { let old=rd16(f.bytes(),r.offset+2*k); let new=desired[i][k]; if old!=new { edits.push((r.offset+2*k,old,new)); } }
    }
    // All checks precede writes; no partial edit on a malformed record.
    for (off,old,new) in &edits { f.set_record_u16(22,*off,*old,*new)?; }
    Ok(edits.len())
}

/// Compare the structural contract of R4 and a candidate. Page 19 is explicitly
/// allowed to change its display/background but never its touch records.
/// Page 18 and 21 touch blocks remain byte-identical. Home/timer touch records
/// may move but retain type, length, code and goto. Page 22 button codes stay fixed.
pub fn structural_gate(r4: &InterfaceFile, candidate: &InterfaceFile) -> Res<Vec<String>> {
    if r4.bytes().len()!=candidate.bytes().len() { return deny("file size differs"); }
    if r4.page_table()!=candidate.page_table() || r4.background_table()!=candidate.background_table()
        || r4.icon_table()!=candidate.icon_table() || r4.icon_count()!=candidate.icon_count() { return deny("table offsets/counts differ"); }
    let mut lines=Vec::new();
    for p in 0..PAGE_COUNT {
        let (ad,at)=r4.page_ranges(p)?;
        let (bd,bt)=candidate.page_ranges(p)?;
        let changed=[1,2,3,18,19,21,22].contains(&p);
        if !changed {
            if r4.bytes()[ad.clone()]!=candidate.bytes()[bd.clone()] { return deny(format!("page {} display changed",p)); }
            let ao=r4.background_table()+p*12; let bo=candidate.background_table()+p*12;
            if r4.bytes()[ao..ao+12]!=candidate.bytes()[bo..bo+12] { return deny(format!("page {} background entry changed",p)); }
        }
        if ![1,2,3,22].contains(&p) && r4.bytes()[at.clone()]!=candidate.bytes()[bt.clone()] {
            return deny(format!("page {} touch changed",p));
        }
        if [1,2,3].contains(&p) {
            let aa=r4.touch_records(p)?; let bb=candidate.touch_records(p)?;
            if aa.len()!=bb.len() { return deny(format!("page {} touch count changed",p)); }
            for (x,y) in aa.iter().zip(bb.iter()) {
                if x.rtype!=y.rtype || x.length!=y.length { return deny(format!("page {} touch type/length changed",p)); }
                if x.length==16 && (x.rtype&0x3fff)==1 {
                    for k in 4..8 { if rd16(r4.bytes(),x.offset+k*2)!=rd16(candidate.bytes(),y.offset+k*2) {
                        return deny(format!("page {} touch code/icon/goto changed",p));
                    }}
                } else if r4.bytes()[x.rec..x.offset+x.length]!=candidate.bytes()[y.rec..y.offset+y.length] {
                    return deny(format!("page {} unknown touch record changed",p));
                }
            }
        }
        if p==22 {
            let aa=r4.touch_records(p)?; let bb=candidate.touch_records(p)?;
            if aa.len()!=19 || bb.len()!=19 { return deny("page 22 must have 19 touch records"); }
            for i in 0..16 {
                if aa[i].length!=16 || bb[i].length!=16 { return deny(format!("page 22 touch {} length",i)); }
                for k in [4usize,7usize] { if rd16(r4.bytes(),aa[i].offset+k*2)!=rd16(candidate.bytes(),bb[i].offset+k*2) {
                    return deny(format!("page 22 touch {} code/icon/goto changed",i));
                }}
            }
            if r4.bytes()[aa[18].rec..aa[18].offset+aa[18].length] != candidate.bytes()[bb[18].rec..bb[18].offset+bb[18].length] {
                return deny("page 22 Home touch record changed");
            }
        }
        lines.push(format!("PASS page {:02} structural contract",p));
    }
    Ok(lines)
}

/// Home tile layout input. `None` hides the touch at (0,479) as a 1x1
/// target, matching the existing Home builder. Coordinates are pixels.
#[derive(Clone, Debug)]
pub struct HomeTile {
    pub app: String,
    pub rect: Option<(usize,usize,usize,usize)>,
}

/// The fixed touch code / goto contract of the stock Home screen.
/// These are taken from l99_home_layout_build.APPS, not invented mappings.
pub fn home_action(app: &str) -> Option<(usize,Option<usize>)> {
    match app {
        "play" => Some((32,Some(18))), "data" => Some((32,Some(19))),
        "settings" => Some((32,Some(4))), "screen" => Some((32,Some(16))),
        "colour" => Some((32,Some(17))), "gifs" => Some((96,None)),
        "numpad" => Some((32,Some(21))), "opendeck" => Some((32,Some(22))),
        "photos" => Some((32,Some(20))), "touchpad" => Some((32,Some(23))),
        _ => None,
    }
}

/// Apply all ten Home tile positions. All actions must be present exactly once,
/// and all corresponding touch records must exist exactly once before writing.
/// This changes rectangles only; no touch code, goto, or icon is modified.
pub fn apply_home_tiles(f: &mut InterfaceFile, tiles: &[HomeTile]) -> Res<usize> {
    let expected=["play","data","settings","screen","colour","gifs","numpad","opendeck","photos","touchpad"];
    if tiles.len()!=expected.len() { return deny("Home needs exactly ten tile entries"); }
    let records=f.touch_buttons(1)?;
    let mut plan=Vec::new();
    for app in expected {
        let hits:Vec<_>=tiles.iter().filter(|t| t.app==app).collect();
        if hits.len()!=1 { return deny(format!("Home app {} must occur exactly once",app)); }
        let (code,goto)=home_action(app).ok_or_else(|| Failure::Refused("unknown Home app".to_string()))?;
        let found:Vec<_>=records.iter().filter(|r|r.code==code && goto.map_or(r.goto==0xffff,|g|r.goto==g)).collect();
        if found.len()!=1 { return deny(format!("Home action {} must match exactly one touch record",app)); }
        let (x,y,w,h)=hits[0].rect.unwrap_or((0,479,1,1));
        if w==0 || h==0 || x.checked_add(w).map_or(true,|v|v>320) || y.checked_add(h).map_or(true,|v|v>480) {
            return deny(format!("Home tile {} rectangle invalid",app));
        }
        plan.push((found[0].offset,[x,y,x+w-1,y+h-1]));
    }
    let mut edits=0;
    for (off,rect) in plan {
        for (k,value) in rect.iter().enumerate() {
            let at=off+2*k; let old=rd16(f.bytes(),at);
            if old!=*value { f.set_record_u16(1,at,old,*value)?; edits+=1; }
        }
    }
    Ok(edits)
}

/// Page 19 art is supplied by the Rust renderer (P2), not Python.
/// Keep the stock widgets/variables and touch records. The two title/back
/// indicators are hidden by pointing at a verified 1x1 transparent icon.
/// Page 19 sprite IDs 314..316 must retain their original dimensions.
pub fn apply_page19_art(
    f: &mut InterfaceFile,
    background: &[u16],
    sprites: &[(usize,Vec<u16>)],
    blank_icon: usize,
) -> Res<()> {
    use crate::interface::FORMAT_ARGB4444;
    if background.len()!=320*480 { return deny("Page 19 background must be 320x480"); }
    if sprites.len()!=3 { return deny("Page 19 needs three sprites (314..316)"); }
    let blank=f.icon(blank_icon,0)?;
    if blank!=f.icon(blank_icon,1)? || blank.width!=1 || blank.height!=1 || blank.format!=FORMAT_ARGB4444 {
        return deny("Page 19 blank icon must be a 1x1 ARGB4444 icon in both banks");
    }
    if f.pixels(blank_icon,0)? != vec![0u16] { return deny("Page 19 blank icon is not transparent"); }
    for (i,(id,px)) in sprites.iter().enumerate() {
        if *id!=314+i { return deny(format!("Page 19 expected sprite {}",314+i)); }
        let a=f.icon(*id,0)?;
        if a!=f.icon(*id,1)? || a.format!=FORMAT_ARGB4444 || a.width*a.height!=px.len() {
            return deny(format!("Page 19 sprite {} dimensions/format differ",id));
        }
    }
    // The two indicators must exist exactly once before any image data is written.
    for id in [254usize,119usize] {
        let count=f.indicators(19)?.iter().filter(|r|r.first==id).count();
        if count!=1 { return deny(format!("Page 19 indicator {} occurs {} times",id,count)); }
    }
    f.set_background(19,background)?;
    for (id,px) in sprites { let a=f.icon(*id,0)?; f.place_icon(*id,a.width,a.height,px,FORMAT_ARGB4444)?; }
    f.set_indicator(19,254,0,0,blank_icon)?;
    f.set_indicator(19,119,0,0,blank_icon)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn home_actions_are_unique_and_known() {
        assert_eq!(home_action("play"),Some((32,Some(18))));
        assert_eq!(home_action("gifs"),Some((96,None)));
        assert_eq!(home_action("opendeck"),Some((32,Some(22))));
        assert_eq!(home_action("unknown"),None);
    }
    #[test] fn empty_home_layout_is_refused() {
        use crate::synthetic;
        let f=InterfaceFile::open_with(synthetic::image(),synthetic::profile()).unwrap();
        let mut f=f;
        assert!(apply_home_tiles(&mut f,&[]).is_err());
    }
    #[test] fn empty_layout_and_bad_rows() {
        assert!(check(4,&[]).is_ok());
        assert!(check(5,&[]).is_err());
    }
    #[test] fn bad_brick_is_refused_before_device_io() {
        let b=Brick{x:10,y:0,w:3,h:1,btn:0};
        assert!(check(4,&[b]).is_err());
    }
}
