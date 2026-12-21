use super::*;
use crate::career::tests::data;
use opensh_formats::ini::Comments;

/// A small `Basic.cfg` of our own with the dockyard sections.
pub(crate) const YARD: &str = "[SUBMARINE0]\nVersion0=0\nName0=IIA\nMonth0=7\nYear0=1939\n\
    Version1=1\nName1=IID\nMonth1=10\nYear1=1939\nNrMaxOff=4\nNrMaxPO=9\nNrMaxSeamen=14\n\
    [SUBMARINE1]\nVersion0=0\nName0=VIIB\nMonth0=10\nYear0=1939\nVersion1=1\nName1=VIIC\n\
    Month1=4\nYear1=1940\nNrMaxOff=5\nNrMaxPO=16\nNrMaxSeamen=30\n\
    [SUBMARINE_AMMO0]\nType=0\nVersion=0\nNbYears=1\nYear0=1939\nZ01_00=0\nA01_00=8\n\
    Batteries_00=1263\nAftBatteries_00=1263\nHydrophone_00=1270\nRenown0=0\n\
    ForeTube00=0\nForeTube01=0\nForeTube02=0\nForeResIntern00=0\nForeResIntern01=2\n\
    [SUBMARINE_AMMO1]\nType=0\nVersion=1\nNbYears=1\nYear0=1939\nZ01_00=1\nA01_00=8\nRenown0=500\n\
    [SUBMARINE_AMMO2]\nType=1\nVersion=1\nNbYears=2\nYear0=1940\nZ01_00=5\nM01_00=1\nA01_00=8\n\
    Hydrophone_00=1270\nRenown0=3000\nYear1=1942\nZ01_10=6\nM01_10=1\nA01_10=7\nA02_10=7\n\
    Hydrophone_10=1270\nRenown1=2500\nForeTube00=2\nForeTube01=2\nForeTube02=2\nForeTube03=2\n\
    ForeTube10=2\nForeTube11=2\nForeTube12=2\nForeTube13=2\n\
    [TORPEDO_TYPE0]\nIdx=0\nYear=1939\nMonth=1\nRenown=0\n\
    [TORPEDO_TYPE2]\nIdx=2\nYear=1939\nMonth=1\nRenown=0\n\
    [TORPEDO_TYPE5]\nIdx=5\nYear=1943\nMonth=7\nPrototypeYear=1942\nPrototypeMonth=11\nRenown=500\n\
    [CONING_TYPE0]\nIdx=0\nYear=1939\nMonth=1\nSubNb=1\nSubType0=0\nSubVersion0=0\nA01=8\nRenown=0\n\
    [CONING_TYPE5]\nIdx=5\nYear=1940\nMonth=4\nSubNb=1\nSubType0=1\nSubVersion0=1\nM01=1\nA01=8\nRenown=0\n\
    [CONING_TYPE6]\nIdx=6\nYear=1942\nMonth=1\nSubNb=1\nSubType0=1\nSubVersion0=1\nM01=1\nA01=7\nA02=7\nRenown=500\n\
    [AMMO_TYPE1]\nIdx=1\nYear=1939\nMonth=1\nAP=40\nHE=160\nRenown=0\n\
    [AMMO_TYPE6]\nIdx=6\nYear=1940\nMonth=7\nAP=2000\nRenown=0\n\
    [AMMO_TYPE7]\nIdx=7\nYear=1943\nMonth=1\nAP=1000\nRenown=0\n\
    [AMMO_TYPE8]\nIdx=8\nYear=1939\nMonth=1\nAP=1000\nRenown=0\n\
    [Z01]\nDaysSpent=21\n[M01]\nDaysSpent=2\nNbGuns=1\nIdx0=1\n\
    [A01]\nDaysSpent=2\nNbGuns=3\nIdx0=6\nIdx1=7\nIdx2=8\n[A02]\nDaysSpent=2\nNbGuns=2\nIdx0=6\nIdx1=7\n\
    [EQUIP0]\nDaysSpent=3\nNb=2\nNameIdx0=1260\nYear0=1940\nMonth0=2\nNbSub0=2\nSub00=0\nSub01=1\n\
    Renown0=500\nName0=Blower\nSpeedBoost0=1.1\nNameIdx1=1262\nYear1=1943\nMonth1=7\nNbSub1=1\n\
    Sub10=1\nRenown1=400\nName10=Boat_SNK\n\
    [EQUIP1]\nDaysSpent=3\nNb=1\nNameIdx0=1263\nYear0=1939\nMonth0=1\nNbSub0=1\nSub00=0\nRenown0=0\nEnergy0=1\n\
    [EQUIP4]\nDaysSpent=1\nNb=2\nNameIdx0=1275\nYear0=1942\nMonth0=2\nNbSub0=1\nSub00=1\nRenown0=250\n\
    Name00=Radar\nNameIdx1=1278\nYear1=1944\nMonth1=3\nNbSub1=1\nSub10=1\nVers10=3\nRenown1=1200\n";

pub(crate) fn yard() -> (Catalogue, Ini) {
    let ini = Ini::parse_str(YARD, Comments::Inline);
    (Catalogue::parse(&ini), ini)
}

/// The test career moved to a VIIC in `date` with `renown`.
fn viic(date: &str, renown: f64) -> (Career, CareerRules) {
    let d = data();
    let (_, ini) = yard();
    let rules = CareerRules::parse(&ini);
    let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
    c.date = CampaignTime::parse(date).unwrap();
    (c.arrived, c.planned) = (c.date, c.date);
    c.orders.as_mut().unwrap().start = c.date;
    c.boat = (1, 1);
    c.fit = BoatFit::year_default(&ini, (1, 1), c.date.ymd_hm().0).unwrap();
    c.torpedoes = rules.default_load((1, 1), 1942);
    c.renown = renown;
    (c, rules)
}

#[test]
fn the_catalogue_reads_the_sections() {
    let (c, _) = yard();
    assert_eq!(c.boats.len(), 4);
    let viic = c.boat((1, 1)).unwrap();
    assert_eq!(
        (viic.name.as_str(), ym_parts(viic.from)),
        ("VIIC", (1940, 4))
    );
    assert_eq!(
        (viic.price(1941), viic.price(1943), viic.price(1930)),
        (3000.0, 2500.0, 3000.0)
    );
    assert_eq!(c.tower(6).unwrap().guns.len(), 3);
    assert_eq!(c.tower(6).unwrap().name_string(), 1226);
    assert_eq!(c.mounts_of(GunPos::A01), &[6, 7, 8]);
    assert_eq!((c.days_of("Z01"), c.days_of("A02")), (21, 2));
    let t5 = c.torpedo(5).unwrap();
    // On sale from its regular date, not from the prototype's.
    assert_eq!((ym_parts(t5.from), t5.price), ((1943, 7), 500.0));
    let snorkel = c.equip(1262).unwrap();
    assert_eq!(snorkel.slots, vec![Slot::Snorkel]);
    assert_eq!(c.equip(1260).unwrap().speed_boost, Some(1.1));
    assert_eq!(
        c.equip(1263).unwrap().slots,
        vec![Slot::Batteries, Slot::AftBatteries]
    );
    let fumo64 = c.equip(1278).unwrap();
    assert!(fumo64.fits((1, 3)) && !fumo64.fits((1, 1)));
    assert_eq!(fumo64.category_string(), 1254);
    assert_eq!(category_string("SPECIAL1"), Some(1301));
}

#[test]
fn purchases_follow_renown_date_and_boat() {
    let (cat, ini) = yard();
    let (mut c, rules) = viic("1942-03-01T08:00", 600.0);
    // The first tower of the VIIC, as before 1942.
    c.fit.tower = Some(5);
    c.fit.guns.remove(&GunPos::A02);
    // Radar: in 1942-03 for 250.
    assert_eq!(cat.check(&c, &rules, Item::Equip(1275)), Ok(()));
    // Snorkel: not before 1943-07.
    assert_eq!(
        cat.check(&c, &rules, Item::Equip(1262)),
        Err(Refusal::NotYet { from: (1943, 7) })
    );
    // FuMO 64: VIIC/42 only.
    assert_eq!(
        cat.check(&c, &rules, Item::Equip(1278)),
        Err(Refusal::DoesNotFit)
    );
    let planned = c.orders.as_ref().unwrap().start;
    assert_eq!(
        cat.buy(&mut c, &rules, Some(&ini), Item::Equip(1275)),
        Ok(250.0)
    );
    assert_eq!(c.renown, 350.0);
    assert_eq!(c.fit.get(Slot::Radar), Some(1275));
    assert_eq!(c.refit_days, 1);
    assert_eq!(
        cat.check(&c, &rules, Item::Equip(1275)),
        Err(Refusal::AlreadyFitted)
    );
    // The tower VIIC/2 costs 500: not enough renown left.
    let r = cat.check(&c, &rules, Item::Tower(6)).unwrap_err();
    assert_eq!(r, Refusal::NotEnoughRenown { price: 500.0 });
    assert_eq!(r.string(), Some(48));
    c.renown += 1000.0;
    cat.buy(&mut c, &rules, Some(&ini), Item::Tower(6)).unwrap();
    assert_eq!(c.fit.tower, Some(6));
    assert_eq!(c.fit.guns.get(&GunPos::A02), Some(&7));
    // A second light flak position now exists; the twin mount from 1940-07 fits it.
    assert_eq!(cat.check(&c, &rules, Item::Gun(GunPos::A02, 6)), Ok(()));
    assert_eq!(
        cat.check(&c, &rules, Item::Gun(GunPos::S01, 2)),
        Err(Refusal::Unknown)
    );
    // 21 days for the tower, on top of the radar's day: the departure moves by both.
    assert_eq!(c.refit_days, 22);
    assert_eq!(
        c.orders.as_ref().unwrap().start,
        CampaignTime(planned.0 + 22 * MINUTES_PER_DAY)
    );
    // Boats: no downgrade; a newer one only from its date.
    assert_eq!(
        cat.check(&c, &rules, Item::Boat((0, 1))),
        Err(Refusal::Downgrade)
    );
    assert!(
        c.log
            .iter()
            .any(|e| matches!(&e.event, LogEvent::Bought { price, .. } if *price == 250.0))
    );
}

#[test]
fn torpedoes_replace_the_free_load() {
    let (cat, ini) = yard();
    let (mut c, rules) = viic("1943-07-01T08:00", 1200.0);
    c.stock.left = vec![(5, 3)];
    let before: u32 = c.torpedoes.iter().map(|(_, n)| n).sum();
    assert!(before > 0);
    cat.buy(&mut c, &rules, Some(&ini), Item::Torpedo(5))
        .unwrap();
    cat.buy(&mut c, &rules, Some(&ini), Item::Torpedo(5))
        .unwrap();
    assert_eq!(c.renown, 200.0);
    assert!(c.torpedoes.contains(&(5, 2)));
    // Two bought from the stock; the two they replaced went back to it.
    assert_eq!(c.stock.left, vec![(2, 2), (5, 1)]);
    assert_eq!(c.torpedoes.iter().map(|(_, n)| n).sum::<u32>(), before);
    assert!(matches!(
        cat.check(&c, &rules, Item::Torpedo(5)),
        Err(Refusal::NotEnoughRenown { .. })
    ));
    // Not before the regular date, prototypes or not.
    let (mut c, rules) = viic("1943-06-01T08:00", 5000.0);
    c.stock.left = vec![(5, 3)];
    assert_eq!(
        cat.check(&c, &rules, Item::Torpedo(5)),
        Err(Refusal::NotYet { from: (1943, 7) })
    );
}

/// The flotilla's stock limits what can be bought: a type it has none of is not offered, the
/// last one sold is out of stock; the standard load is aboard whatever the stock.
#[test]
fn the_stock_limits_the_torpedoes_bought() {
    let (cat, ini) = yard();
    let (mut c, rules) = viic("1943-08-01T08:00", 5000.0);
    let offered = |c: &Career| -> Vec<usize> {
        cat.offers(c, &rules)
            .iter()
            .filter_map(|o| match o.item {
                Item::Torpedo(t) => Some(t),
                _ => None,
            })
            .collect()
    };
    c.stock.left = Vec::new();
    assert_eq!(offered(&c), vec![2], "only the type aboard");
    assert_eq!(
        cat.check(&c, &rules, Item::Torpedo(5)),
        Err(Refusal::OutOfStock)
    );
    c.stock.left = vec![(5, 1)];
    assert_eq!(offered(&c), vec![2, 5]);
    cat.buy(&mut c, &rules, Some(&ini), Item::Torpedo(5))
        .unwrap();
    assert_eq!(
        cat.check(&c, &rules, Item::Torpedo(5)),
        Err(Refusal::OutOfStock)
    );
    // The replaced torpedo is on sale again.
    assert_eq!(c.stock.left, vec![(2, 1)]);
}

/// Guns by the boat's type: a gun the standard fits give only to other types is not offered
/// and not sold; the gun a tower brings stays.
#[test]
fn guns_are_offered_to_the_boats_whose_they_are() {
    let text = YARD.replace(
        "[M01]\nDaysSpent=2\nNbGuns=1\nIdx0=1\n",
        "[M01]\nDaysSpent=2\nNbGuns=2\nIdx0=0\nIdx1=1\n",
    ) + "[SUBMARINE2]\nVersion0=0\nName0=IXB\nMonth0=1\nYear0=1939\n\
        [SUBMARINE3]\nVersion0=0\nName0=XXI\nMonth0=1\nYear0=1944\n\
        [SUBMARINE_AMMO3]\nType=2\nVersion=0\nNbYears=1\nYear0=1939\nM01_00=0\nA01_00=8\n\
        [SUBMARINE_AMMO4]\nType=3\nVersion=0\nNbYears=1\nYear0=1944\nZ01_00=9\nA01_00=9\n\
        [CONING_TYPE9]\nIdx=9\nYear=1944\nMonth=1\nSubNb=1\nSubType0=3\nSubVersion0=0\nA01=8\n\
        [AMMO_TYPE0]\nIdx=0\nYear=1939\nMonth=1\n[AMMO_TYPE9]\nIdx=9\nYear=1943\nMonth=1\n";
    let text = text.replace(
        "NbGuns=3\nIdx0=6\nIdx1=7\nIdx2=8\n",
        "NbGuns=4\nIdx0=6\nIdx1=7\nIdx2=8\nIdx3=9\n",
    );
    let ini = Ini::parse_str(&text, Comments::Inline);
    let cat = Catalogue::parse(&ini);
    let guns = |c: &Career, rules: &CareerRules, at: GunPos| -> Vec<u32> {
        cat.offers(c, rules)
            .iter()
            .filter_map(|o| match o.item {
                Item::Gun(p, g) if p == at => Some(g),
                _ => None,
            })
            .collect()
    };
    let (mut c, _) = viic("1944-03-01T08:00", 5000.0);
    let rules = CareerRules::parse(&ini);
    // The Type VII: her deck gun, not the Type IX's; no turret of the Type XXI.
    assert_eq!(guns(&c, &rules, GunPos::M01), vec![1]);
    assert_eq!(guns(&c, &rules, GunPos::A01), vec![6, 7, 8]);
    for item in [Item::Gun(GunPos::M01, 0), Item::Gun(GunPos::A01, 9)] {
        assert_eq!(cat.check(&c, &rules, item), Err(Refusal::DoesNotFit));
    }
    // The Type XXI: the turret; gun 6, which no standard fit names, is anyone's; gun 8 came
    // with the tower and is shown until she has the turret.
    c.boat = (3, 0);
    c.fit.tower = Some(9);
    c.fit.guns = [(GunPos::A01, 8)].into();
    assert_eq!(guns(&c, &rules, GunPos::A01), vec![6, 8, 9]);
    assert_eq!(cat.check(&c, &rules, Item::Gun(GunPos::A01, 9)), Ok(()));
    c.fit.guns = [(GunPos::A01, 9)].into();
    assert_eq!(guns(&c, &rules, GunPos::A01), vec![6, 9]);
}

#[test]
fn a_new_boat_takes_its_year_fit() {
    let (cat, ini) = yard();
    let d = data();
    let rules = CareerRules::parse(&ini);
    let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
    c.date = CampaignTime::parse("1940-06-01T08:00").unwrap();
    c.renown = 3500.0;
    assert_eq!(cat.check(&c, &rules, Item::Boat((1, 1))), Ok(()));
    cat.buy(&mut c, &rules, Some(&ini), Item::Boat((1, 1)))
        .unwrap();
    assert_eq!(
        (c.boat, c.boat_name.as_str(), c.renown),
        ((1, 1), "VIIC", 500.0)
    );
    assert_eq!(c.fit.tower, Some(5));
    assert_eq!(c.orders.as_ref().unwrap().boat, (1, 1));
    assert_eq!(c.crew.seamen, 30);
    assert_eq!(
        parse_item(&describe(Item::Gun(GunPos::A02, 6))),
        Some(Item::Gun(GunPos::A02, 6))
    );
    assert_eq!(
        parse_item(&describe(Item::Boat((1, 1)))),
        Some(Item::Boat((1, 1)))
    );
}

#[test]
fn refits_add_to_the_stay() {
    let t = |s| CampaignTime::parse(s).unwrap();
    let planned = t("1940-03-29T03:10");
    assert_eq!(departure_after_refits(planned, 0), planned);
    assert_eq!(departure_after_refits(planned, 3), t("1940-04-01T03:10"));
}

#[test]
fn a_new_boat_takes_its_types_days_in_the_yard() {
    let (cat, ini) = yard();
    let d = data();
    let mut rules = CareerRules::parse(&ini);
    rules.boats[1].days_in_base = Some(28);
    let mut c = d.new_career("K", 0, 0, Vec::new(), 3).unwrap();
    c.date = CampaignTime::parse("1940-06-01T08:00").unwrap();
    c.planned = c.date;
    c.renown = 3500.0;
    cat.buy(&mut c, &rules, Some(&ini), Item::Boat((1, 1)))
        .unwrap();
    assert_eq!(c.refit_days, 28);
    assert_eq!(c.date, CampaignTime::parse("1940-06-29T08:00").unwrap());
}

/// The emblems by the earned renown (`documentation/open-values/career.md`): none below
/// `FirstRankRenown`, the current flotilla's badge from it, the personal pictures too from
/// `SecondRankRenown`, other flotillas' badges never; spending does not take the right
/// away; a chosen emblem stays with a new boat.
#[test]
fn emblems_follow_the_renown() {
    use crate::emblems::EmblemOffer;
    let (mut cat, ini) = yard();
    let e = |p: &str, f| EmblemOffer {
        path: format!("data/Emblems/SubEmblems/{p}.tga"),
        name: p.to_string(),
        flotilla: f,
    };
    cat.emblems = vec![
        e("Hahn", None),
        e("Flotillas/1st", Some(0)),
        e("Flotillas/7th", Some(1)),
    ];
    cat.emblem_days = 1;
    let emblems = |cat: &Catalogue, c: &Career, rules: &CareerRules| -> Vec<Item> {
        let offered = cat.offers(c, rules);
        offered
            .iter()
            .map(|o| o.item)
            .filter(|i| matches!(i, Item::Emblem(_)))
            .collect()
    };
    // Below `FirstRankRenown` (1000): nothing is offered, nothing may be taken.
    let (mut c, rules) = viic("1941-06-01T08:00", 900.0);
    c.flotilla = 0;
    assert!(emblems(&cat, &c, &rules).is_empty());
    assert_eq!(
        cat.check(&c, &rules, Item::Emblem(1)),
        Err(Refusal::NoEmblemRight)
    );
    // The balance does not count, the earned renown does.
    c.renown = 5000.0;
    assert!(emblems(&cat, &c, &rules).is_empty());
    // From it: the current flotilla's badge.
    c.renown_earned = 1000.0;
    assert_eq!(emblems(&cat, &c, &rules), vec![Item::Emblem(1)]);
    assert_eq!(
        cat.check(&c, &rules, Item::Emblem(0)),
        Err(Refusal::NoEmblemRight)
    );
    assert_eq!(cat.check(&c, &rules, Item::Emblem(1)), Ok(()));
    cat.buy(&mut c, &rules, Some(&ini), Item::Emblem(1))
        .unwrap();
    assert_eq!(c.fit.emblem.as_deref(), Some(cat.emblems[1].path.as_str()));
    assert!(cat.is_fitted(&c, Item::Emblem(1)));
    assert_eq!(
        cat.check(&c, &rules, Item::Emblem(1)),
        Err(Refusal::AlreadyFitted)
    );
    // From `SecondRankRenown` (3500): the personal pictures too, the badge first; the
    // other flotilla's badge never. Spending the balance changes nothing.
    c.renown_earned = 3500.0;
    c.renown = 0.0;
    assert_eq!(
        emblems(&cat, &c, &rules),
        vec![Item::Emblem(1), Item::Emblem(0)]
    );
    assert_eq!(
        cat.check(&c, &rules, Item::Emblem(2)),
        Err(Refusal::NoEmblemRight)
    );
    c.renown = 3500.0;
    assert_eq!(cat.check(&c, &rules, Item::Emblem(0)), Ok(()));
    assert_eq!(
        parse_item(&describe(Item::Emblem(2))),
        Some(Item::Emblem(2))
    );
    // A new boat keeps the emblem.
    let (mut c, rules) = viic("1940-06-01T08:00", 3500.0);
    c.boat = (0, 0);
    c.fit.emblem = Some("x.tga".into());
    cat.buy(&mut c, &rules, Some(&ini), Item::Boat((1, 1)))
        .unwrap();
    assert_eq!(c.fit.emblem.as_deref(), Some("x.tga"));
}
