use super::*;
use crate::buffer::FragmentSpan;

//#[test]
fn show_circles() {
    println!("CIRCLES ");
    for (circle, span) in CIRCLES_SPAN.iter() {
        println!("diameter: {}", circle.radius * 2.0);
        println!();
        println!("{}", span);
        println!();
        println!();
    }
    println!("QUARTER ARCS:");
    for (diameter, (arc, span)) in FLATTENED_QUARTER_ARC_SPAN.iter() {
        println!("diameter: {}", diameter.diameter);
        println!();
        println!("{}", span);
        println!();
        println!();
    }
    println!("HALF ARCS:");
    for (diameter, (arc, span)) in FLATTENED_HALF_ARC_SPAN.iter() {
        println!("diameter: {}", diameter.diameter);
        println!();
        println!("{}", span);
        println!();
        println!();
    }
    println!("THREE QUARTERS ARCS:");
    for (diameter, (arc, span)) in FLATTENED_THREE_QUARTERS_ARC_SPAN.iter() {
        println!("diameter: {}", diameter.diameter);
        println!();
        println!("{}", span);
        println!();
        println!();
    }
    panic!();
}

#[test]
fn test_circle1() {
    let art = r#"
                _.-'''''''-._
              ,'             `.
             /                 \
            .                   .
            |                   |
            |                   |
            |                   |
             \                 /
              `._           _.'
                 '-.......-'
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let groups: Vec<Contacts> = span1.into();
    for (i, group) in groups.iter().enumerate() {
        println!("group{}\n{}", i, group);
    }
    assert_eq!(11, groups.len());
}

#[test]
fn test_half_arc_span5_top() {
    let art = r#"
           ___
         ,'   `.
        /       \

            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_half_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 4.5);
}

#[test]
fn test_half_arc_span5_bottom() {
    let art = r#"
            \       /
             `.___.'

            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_half_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 4.5);
}

#[test]
fn test_half_arc_span5_left() {
    let art = r#"
    __
  ,'
 /
 \
  `.__
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let result = endorse_half_arc_span(&span1);
    assert!(result.is_some());
    let (arc, _) = result.unwrap();
    assert_eq!(arc.radius, 5.0);
    // squashed to end on the `__` strokes
    assert_eq!(arc.ry, Some(4.0));
}

#[test]
fn test_half_arc_span5_right() {
    let art = r#"
         __
           `.
             \
             /
         __.'

            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let result = endorse_half_arc_span(&span1);
    assert!(result.is_some());
    let (arc, _) = result.unwrap();
    assert_eq!(arc.radius, 5.0);
    // squashed to end on the `__` strokes
    assert_eq!(arc.ry, Some(4.0));
}

#[test]
fn test_arc9_top_right() {
    let art = r#"
            __
              `.
                \
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 5.0);
}

#[test]
fn test_arc5_top_right() {
    let art = r#"
            -.
              )
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 2.5);
}

#[test]
fn test_arc5_top_left() {
    let art = r#"
           .-
          (
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 2.5);
}

#[test]
fn test_arc5_bottom_left() {
    let art = r#"
          (
           `-
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 2.5);
}

#[test]
fn test_arc5_bottom_right() {
    let art = r#"
              )
            -'
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 2.5);
}

#[test]
fn test_arc20_top_right() {
    let art = r#"
            ''''-._
                   `.
                     \
                      .
                      |
                      |
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 10.5); //also matched the arc21 radius and since larger it will matched it instead of arc20
}

#[test]
fn test_arc20_top_left() {
    let art = r#"
                    _.-''''
                  ,'
                 /
                .
                |
                |
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 10.5); //also matched the arc21 radius and since larger it will matched it instead of arc20
}

#[test]
fn test_arc20_bottom_left() {
    let art = r#"
                |
                |
                 \
                  `._
                     '-....
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 10.0);
}

/// (accepted, rejects)
fn endorse_art(art: &str) -> (Vec<FragmentSpan>, Vec<Span>) {
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let endorsed = spans.remove(0).endorse();
    (endorsed.accepted, endorsed.rejects)
}

fn count_arcs(accepted: &[FragmentSpan]) -> usize {
    accepted
        .iter()
        .filter(|f| f.fragment.as_arc().is_some())
        .count()
}

#[test]
fn small_circle_with_dot_top_left_is_a_circle() {
    let art = r#"
             .-.
            (   )
             `-'
            "#;
    let (accepted, rejects) = endorse_art(art);
    assert!(rejects.is_empty(), "{:?}", rejects);
    assert_eq!(accepted.len(), 1);
    let circle = accepted[0].fragment.as_circle().expect("circle");
    assert_eq!(circle.radius, 2.0);
}

#[test]
fn circle_with_quote_bottom_left_is_a_circle() {
    let art = r#"
             .--.
            (    )
             '--'
            "#;
    let (accepted, rejects) = endorse_art(art);
    assert!(rejects.is_empty(), "{:?}", rejects);
    assert_eq!(accepted.len(), 1);
    let circle = accepted[0].fragment.as_circle().expect("circle");
    assert_eq!(circle.radius, 2.5);
}

/// a corner character left over from a partial arc match is drawn as text
fn assert_no_loose_text(art: &str) {
    let svg = crate::to_svg(art);
    assert!(!svg.contains("<text"), "{}", svg);
}

#[test]
fn pill_with_quote_bottom_left_has_no_loose_corner() {
    let art = r#"
             .------.
            (        )
             '------'
            "#;
    let (accepted, _rejects) = endorse_art(art);
    assert!(count_arcs(&accepted) >= 1, "{:#?}", accepted);
    assert_no_loose_text(art);
}

/// every end point of an arc must be an end point of a line, else there is a
/// gap or a step where the cap meets the straight edge
fn assert_arcs_meet_lines(art: &str) {
    let (accepted, rejects) = endorse_art(art);
    let mut lines = vec![];
    for span in rejects {
        let fb = crate::buffer::FragmentBuffer::from(span);
        for frag in fb.merge_fragment_spans() {
            if let Some(line) = frag.fragment.as_line() {
                lines.push(line.clone());
            }
        }
    }
    let arcs: Vec<_> = accepted
        .iter()
        .filter_map(|f| f.fragment.as_arc())
        .collect();
    assert!(!arcs.is_empty(), "{:#?}", accepted);
    for arc in arcs {
        for p in [arc.start, arc.end] {
            assert!(
                lines.iter().any(|l| l.start == p || l.end == p),
                "arc end {:?} meets no line: {:#?}",
                p,
                lines
            );
        }
    }
}

#[test]
fn pill_caps_meet_the_edges() {
    assert_arcs_meet_lines(
        r#"
             .------.
            (        )
             '------'
            "#,
    );
}

#[test]
fn ellipse_caps_meet_the_edges() {
    assert_arcs_meet_lines(
        r#"
                ____
              ,'    `.
             (        )
              `.____.'
            "#,
    );
}

#[test]
fn ellipse_and_cylinder_have_both_caps() {
    let ellipse = r#"
                ____
              ,'    `.
             (        )
              `.____.'
            "#;
    let cylinder = r#"
               .-------.
              (         )
              |`-------'|
              |         |
               `-------'
            "#;
    // the line below moves the top left of the span off the left cap
    let pill_over_line = r#"
             .------.
            (        )
             '------'
           ________
            "#;
    for art in [ellipse, cylinder, pill_over_line] {
        let (accepted, _) = endorse_art(art);
        assert_eq!(count_arcs(&accepted), 2, "{}\n{:#?}", art, accepted);
    }
}

#[test]
fn cylinder_has_no_loose_corner() {
    assert_no_loose_text(
        r#"
               .-------.
              (         )
              |`-------'|
              |         |
               `-------'
            "#,
    );
}

#[test]
fn corners_facing_each_other_are_not_a_cap() {
    let art = r#"
        .---.
       /-o-/--
    .-/ / /->
   ( *  \/
    '-.  \
       \ /
        '
            "#;
    let (accepted, _) = endorse_art(art);
    assert_eq!(count_arcs(&accepted), 0, "{:#?}", accepted);
}

/// rows of touching pills
fn pills(columns: usize, rows: usize) -> String {
    let mut art = String::new();
    for _ in 0..rows {
        for line in [" .--. ", "(    )", " '--' "] {
            art.push_str(&line.repeat(columns));
            art.push('\n');
        }
    }
    art
}

/// A span of touching shapes is searched for caps in one pass over an index of its
/// cells. Rescanning the whole span for every cap took 16 s for 40 x 12 of these.
#[test]
fn every_touching_pill_gets_a_cap() {
    let cell_buffer = CellBuffer::from(pills(8, 4).as_str());
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let accepted = spans.remove(0).endorse().accepted;
    let circles = accepted.iter().filter(|f| f.fragment.as_circle().is_some()).count();
    // only the first pill is at the top left of the span, where whole circles are matched
    assert_eq!((circles, count_arcs(&accepted)), (1, 31));
}

#[test]
fn test_arc20_bottom_right() {
    let art = r#"
                          |
                          |
                         /
                      _.'
                ....-'
            "#;
    let cell_buffer = CellBuffer::from(art);
    let mut spans: Vec<Span> = (&cell_buffer).into();
    assert_eq!(spans.len(), 1);
    let span1 = spans.remove(0);
    let (arc, _) = endorse_quarter_arc_span(&span1).unwrap();
    assert_eq!(arc.radius, 10.0);
}
