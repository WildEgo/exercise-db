#!/usr/bin/env python3
"""Builds `data/seed.json`, the curated exercise catalogue and default programs.

The catalogue is written from scratch for hypertr0phy: every row, cue and
translation here is original, so no upstream dataset (wger or otherwise) has to
be trusted for freshness or correctness. The snake_case enums match the API's
validated vocabularies; the generator only exists so the data stays reviewable
and the JSON is always valid.

Exercises are identified by numeric id everywhere (the API has no slugs). The
`slug` strings below are only authoring keys: they link alternatives and
programs inside this file and are never written to the seed.

Run from the repository root:

    python3 scripts/generate_seed.py
"""

import json
from pathlib import Path

# The fixed muscle vocabulary the API validates against.
MUSCLES = [
    "chest",
    "back",
    "shoulders",
    "biceps",
    "triceps",
    "quads",
    "hamstrings",
    "glutes",
    "calves",
    "abs",
]


def E(slug, muscle, equipment, mechanic, can_unilateral, tier, en, pt, es, fr,
      aliases, secondary, alternatives, cue):
    """One exercise row; multi-value fields are `;` separated."""
    return {
        "slug": slug,
        "muscle": muscle,
        "equipment": equipment,
        "mechanic": mechanic,
        "can_unilateral": can_unilateral,
        "joint_tier": tier,
        "locales": {"en": en, "pt": pt, "es": es, "fr": fr},
        "aliases": [a for a in aliases.split(";") if a],
        "secondary": [s for s in secondary.split(";") if s],
        "alternatives": [a for a in alternatives.split(";") if a],
        "form_cue": cue,
    }


EXERCISES = [
    # ---- Chest -------------------------------------------------------------
    E("barbell-bench-press", "chest", "barbell", "compound", False, 3,
      "Barbell Bench Press", "Supino Reto com Barra", "Press de Banca con Barra", "Développé Couché à la Barre",
      "Bench Press;Flat Bench", "shoulders;triceps", "dumbbell-bench-press;machine-chest-press;push-up",
      "Plant the feet, pin the shoulder blades back and down, and lower the bar to mid-chest with the elbows at about 45 degrees. Drive the floor away and press without bouncing off the chest."),
    E("dumbbell-bench-press", "chest", "dumbbell", "compound", True, 2,
      "Dumbbell Bench Press", "Supino Reto com Halteres", "Press de Banca con Mancuernas", "Développé Couché aux Haltères",
      "DB Bench", "shoulders;triceps", "barbell-bench-press;machine-chest-press",
      "Start with the dumbbells stacked over the shoulders, lower until the upper arms are level with the torso, then press back up in a shallow arc without clanging the bells together."),
    E("machine-chest-press", "chest", "machine", "compound", False, 1,
      "Machine Chest Press", "Supino Máquina", "Press de Pecho en Máquina", "Développé Poitrine à la Machine",
      "", "shoulders;triceps", "dumbbell-bench-press;cable-chest-fly",
      "Set the handles at mid-chest height, keep the wrists stacked over the elbows, and stop the press just short of lockout so the chest keeps the tension."),
    E("incline-dumbbell-press", "chest", "dumbbell", "compound", True, 2,
      "Incline Dumbbell Press", "Supino Inclinado com Halteres", "Press Inclinado con Mancuernas", "Développé Incliné aux Haltères",
      "Incline Press", "shoulders;triceps", "barbell-bench-press;machine-chest-press",
      "Set the bench around 30 degrees, keep the ribcage down, and lower the bells until the upper arms are just below torso level. Press up and slightly inward, never behind the head."),
    E("cable-chest-fly", "chest", "cable", "isolation", True, 1,
      "Cable Chest Fly", "Crucifixo no Cabo", "Aperturas en Polea", "Écarté à la Poulie",
      "Cable Fly", "shoulders", "dumbbell-fly;machine-chest-press",
      "Stand tall with a slight forward lean, keep a soft elbow bend, and bring the hands together in front of the sternum. Let the arms open only to a comfortable stretch."),
    E("dumbbell-fly", "chest", "dumbbell", "isolation", True, 2,
      "Dumbbell Fly", "Crucifixo com Halteres", "Aperturas con Mancuernas", "Écarté aux Haltères",
      "DB Fly", "shoulders", "cable-chest-fly",
      "Lower the bells with the elbows fixed in a gentle bend, stop when the chest feels loaded, and hug them back together without turning it into a press."),
    E("push-up", "chest", "bodyweight", "compound", False, 1,
      "Push-Up", "Flexão de Braços", "Flexión de Brazos", "Pompe",
      "Press-Up", "shoulders;triceps;abs", "machine-chest-press;chest-dip",
      "Keep a straight line from head to heels, tuck the elbows to about 45 degrees, and touch the floor with the chest before pressing back up."),
    E("chest-dip", "chest", "bodyweight", "compound", False, 2,
      "Chest Dip", "Dip para Peito", "Fondos para Pecho", "Dips Poitrine",
      "Dips", "triceps;shoulders", "push-up;machine-chest-press",
      "Lean the torso forward slightly, lower until the upper arms are parallel to the floor, and stop if the front of the shoulder pinches."),

    # ---- Back --------------------------------------------------------------
    E("pull-up", "back", "bodyweight", "compound", False, 2,
      "Pull-Up", "Barra Fixa", "Dominadas", "Tractions",
      "Pullup", "biceps;abs", "lat-pulldown-neutral;chin-up",
      "Start from a dead hang with the shoulders active, pull the elbows down toward the ribs until the chin clears the bar, and lower under control without swinging."),
    E("chin-up", "back", "bodyweight", "compound", False, 2,
      "Chin-Up", "Barra Fixa Supinada", "Dominadas Supinas", "Tractions Supination",
      "Chinup", "biceps", "pull-up;lat-pulldown-neutral",
      "Use a shoulder-width underhand grip, keep the ribs down, and pull the chest toward the bar. Lower all the way without letting the shoulders shrug up."),
    E("lat-pulldown-neutral", "back", "cable", "compound", True, 1,
      "Neutral-Grip Lat Pulldown", "Puxada Aberta Pegada Neutra", "Jalón al Pecho Agarre Neutro", "Tirage Vertical Prise Neutre",
      "Lat Pulldown", "biceps", "pull-up;seated-cable-row",
      "Depress the shoulder blades before the arms move, pull the handles to the collarbone, and return slowly without letting the weight lift the shoulders."),
    E("barbell-bent-over-row", "back", "barbell", "compound", False, 3,
      "Barbell Bent-Over Row", "Remada Curvada com Barra", "Remo con Barra", "Rowing Barre",
      "Barbell Row", "biceps;hamstrings", "chest-supported-row;seated-cable-row",
      "Hinge to about 45 degrees with a neutral spine, pull the bar toward the lower ribs, and keep the torso still while the elbows drive back."),
    E("chest-supported-row", "back", "machine", "compound", False, 1,
      "Chest-Supported Row", "Remada com Apoio no Peito", "Remo con Apoyo en el Pecho", "Rowing avec Appui Poitrine",
      "T-Bar Row", "biceps", "barbell-bent-over-row;seated-cable-row",
      "Keep the chest glued to the pad, pull the elbows past the torso, and pause for a beat without lifting the chest to help the weight."),
    E("seated-cable-row", "back", "cable", "compound", True, 1,
      "Seated Cable Row", "Remada Sentada no Cabo", "Remo Sentado en Polea", "Rowing Assis à la Poulie",
      "Cable Row", "biceps", "chest-supported-row;single-arm-dumbbell-row",
      "Sit tall with a neutral spine, let the shoulder blades travel forward on the stretch, and pull the handle to the navel without leaning back."),
    E("single-arm-dumbbell-row", "back", "dumbbell", "compound", True, 2,
      "Single-Arm Dumbbell Row", "Remada Unilateral com Halter", "Remo Unilateral con Mancuerna", "Rowing Unilatéral aux Haltères",
      "One-Arm Row", "biceps", "seated-cable-row;chest-supported-row",
      "Brace a hand on the bench, keep the hips square, and row the dumbbell to the hip in one line. Lower it until the lat is fully stretched."),
    E("straight-arm-pulldown", "back", "cable", "isolation", True, 1,
      "Straight-Arm Pulldown", "Puxada com Braços Estendidos", "Jalón con Brazos Rectos", "Tirage Bras Tendus",
      "Straight Arm Pullover", "abs;triceps", "lat-pulldown-neutral",
      "Stand a step back from the stack, keep the elbows almost straight, and sweep the bar to the thighs with the lats, not the arms."),
    E("barbell-deadlift", "back", "barbell", "compound", False, 3,
      "Conventional Deadlift", "Peso Morto Convencional", "Peso Muerto Convencional", "Soulevé de Terre Conventionnel",
      "Deadlift", "hamstrings;glutes;abs", "barbell-rdl;sumo-deadlift",
      "Set the bar over the mid-foot, brace hard, and push the floor away while the bar drags close to the shins. Lock out with the hips, never by leaning back."),
    E("barbell-shrug", "back", "barbell", "isolation", False, 3,
      "Barbell Shrug", "Encolhimento com Barra", "Encogimiento con Barra", "Haussement d'Épaules à la Barre",
      "Shrug", "shoulders", "cable-face-pull",
      "Hold the bar at arm's length, lift the shoulders straight toward the ears, and pause at the top without rolling them or bending the elbows."),

    # ---- Shoulders ---------------------------------------------------------
    E("overhead-barbell-press", "shoulders", "barbell", "compound", False, 3,
      "Overhead Barbell Press", "Desenvolvimento com Barra", "Press Militar con Barra", "Développé Militaire",
      "Military Press;OHP", "triceps;abs", "dumbbell-shoulder-press;machine-shoulder-press",
      "Squeeze the glutes and brace the trunk, press the bar in a straight line past the forehead, and finish with the biceps beside the ears."),
    E("dumbbell-shoulder-press", "shoulders", "dumbbell", "compound", True, 2,
      "Seated Dumbbell Shoulder Press", "Desenvolvimento Sentado com Halteres", "Press de Hombros con Mancuernas", "Développé Épaules aux Haltères",
      "DB Shoulder Press", "triceps", "overhead-barbell-press;machine-shoulder-press",
      "Keep the back against the pad, start with the bells at ear height, and press until the arms are long without shrugging the shoulders up."),
    E("machine-shoulder-press", "shoulders", "machine", "compound", False, 1,
      "Machine Shoulder Press", "Desenvolvimento Máquina", "Press de Hombros en Máquina", "Développé Épaules à la Machine",
      "", "triceps", "dumbbell-shoulder-press;cable-lateral-raise",
      "Line the handles up with the ears, keep the ribs stacked over the hips, and stop just before lockout so the delts stay loaded."),
    E("cable-lateral-raise", "shoulders", "cable", "isolation", True, 1,
      "Cable Lateral Raise", "Elevação Lateral no Cabo", "Elevación Lateral en Polea", "Élévation Latérale à la Poulie",
      "Single-Arm Cable Lateral", "back", "dumbbell-lateral-raise",
      "Stand side-on to the stack, lead with the elbow, and raise the arm to shoulder height without shrugging or swinging the torso."),
    E("dumbbell-lateral-raise", "shoulders", "dumbbell", "isolation", True, 2,
      "Dumbbell Lateral Raise", "Elevação Lateral com Halteres", "Elevación Lateral con Mancuernas", "Élévation Latérale aux Haltères",
      "Side Raise", "back", "cable-lateral-raise",
      "Lean forward a few degrees, keep a small bend in the elbows, and lift the bells out to the sides until the arms are level with the floor."),
    E("reverse-pec-deck", "shoulders", "machine", "isolation", False, 1,
      "Reverse Pec Deck", "Peck Deck Invertido", "Pec Deck Invertido", "Pec Deck Inversé",
      "Rear Delt Fly", "back", "cable-face-pull",
      "Face the pad with the chest supported, keep the elbows at shoulder height, and sweep the handles back in a wide arc without pinching the shoulder blades."),
    E("cable-face-pull", "shoulders", "cable", "isolation", True, 1,
      "Cable Face Pull", "Face Pull no Cabo", "Face Pull en Polea", "Face Pull à la Poulie",
      "Facepull", "back", "reverse-pec-deck;cable-front-raise",
      "Pull the rope toward the eyebrows with the elbows high, finishing with the thumbs pointing back. Keep the ribs down and the neck relaxed."),
    E("cable-front-raise", "shoulders", "cable", "isolation", True, 1,
      "Cable Front Raise", "Elevação Frontal no Cabo", "Elevación Frontal en Polea", "Élévation Frontale à la Poulie",
      "", "chest", "cable-lateral-raise",
      "Face away from the stack, keep a soft elbow, and raise the handle to eye level with the front delt while the torso stays still."),

    # ---- Biceps ------------------------------------------------------------
    E("barbell-curl", "biceps", "barbell", "isolation", False, 3,
      "Barbell Curl", "Rosca Direta com Barra", "Curl con Barra", "Curl à la Barre",
      "Standing Curl", "", "hammer-curl;cable-preacher-curl",
      "Keep the elbows pinned at the ribs, curl until the forearms are just past vertical, and lower slowly without leaning back."),
    E("incline-dumbbell-curl", "biceps", "dumbbell", "isolation", True, 2,
      "Incline Dumbbell Curl", "Rosca Inclinada com Halteres", "Curl Inclinado con Mancuernas", "Curl Incliné aux Haltères",
      "Incline Curl", "", "cable-preacher-curl;cable-bayesian-curl",
      "Sit back on an incline bench so the arms hang behind the body, curl with the upper arms still, and let the biceps stretch fully at the bottom."),
    E("cable-preacher-curl", "biceps", "cable", "isolation", True, 1,
      "Cable Preacher Curl", "Rosca Scott no Cabo", "Curl Scott en Polea", "Curl Prédicateur à la Poulie",
      "Preacher Curl", "", "incline-dumbbell-curl",
      "Rest the upper arms on the pad, curl until the forearms are vertical, and stop the lowering before the elbows snap straight."),
    E("hammer-curl", "biceps", "dumbbell", "isolation", True, 2,
      "Hammer Curl", "Rosca Martelo", "Curl Martillo", "Curl Marteau",
      "Neutral Curl", "", "barbell-curl;cable-preacher-curl",
      "Keep the palms facing each other the whole way, curl without rotating the wrists, and lower until the arms are straight."),
    E("cable-bayesian-curl", "biceps", "cable", "isolation", True, 1,
      "Cable Bayesian Curl", "Rosca Bayesiana no Cabo", "Curl Bayesiano en Polea", "Curl Bayésien à la Poulie",
      "Behind-the-Body Curl", "", "incline-dumbbell-curl",
      "Face away from the stack so the arm is behind the torso, curl with the elbow fixed, and let the cable pull the biceps into a long stretch at the bottom."),

    # ---- Triceps -----------------------------------------------------------
    E("cable-triceps-pushdown", "triceps", "cable", "isolation", True, 1,
      "Cable Triceps Pushdown", "Tríceps na Polia", "Extensión de Tríceps en Polea", "Extension Triceps à la Poulie",
      "Pushdown;Rope Pushdown", "", "overhead-cable-triceps-extension;skull-crusher",
      "Keep the elbows glued to the sides, push the handle down until the arms are straight, and let it rise only to elbow height."),
    E("overhead-cable-triceps-extension", "triceps", "cable", "isolation", True, 1,
      "Overhead Cable Triceps Extension", "Tríceps Francês no Cabo", "Extensión de Tríceps sobre la Cabeza", "Extension Triceps au-dessus de la Tête",
      "Overhead Extension", "", "cable-triceps-pushdown",
      "Face away from the stack with the elbows high, extend the arms forward without flaring, and keep the ribs down."),
    E("skull-crusher", "triceps", "barbell", "isolation", False, 3,
      "EZ-Bar Skull Crusher", "Tríceps Testa com Barra W", "Extensión de Tríceps Acostado", "Barre au Front",
      "Lying Triceps Extension", "", "overhead-cable-triceps-extension;cable-triceps-pushdown",
      "Lie with the upper arms angled back slightly, lower the bar beside the head by bending only the elbows, and stop if the elbows feel pinched."),
    E("close-grip-bench-press", "triceps", "barbell", "compound", False, 3,
      "Close-Grip Bench Press", "Supino Fechado", "Press de Banca Agarre Cerrado", "Développé Couché Prise Serrée",
      "CGBP", "chest;shoulders", "cable-triceps-pushdown;bench-dip",
      "Use a grip just inside shoulder width, keep the elbows tucked, and lower the bar to the lower chest before pressing back over the shoulder joint."),
    E("bench-dip", "triceps", "bodyweight", "compound", False, 2,
      "Bench Dip", "Dip no Banco", "Fondos en Banco", "Dips sur Banc",
      "", "chest;shoulders", "close-grip-bench-press",
      "Keep the hips close to the bench, lower only until the upper arms are parallel to the floor, and press through the palms without shrugging."),
    E("dumbbell-kickback", "triceps", "dumbbell", "isolation", True, 2,
      "Dumbbell Kickback", "Tríceps Coice com Halter", "Patada de Tríceps con Mancuerna", "Kickback aux Haltères",
      "Triceps Kickback", "", "cable-triceps-pushdown",
      "Hinge forward, pin the upper arm beside the torso, and straighten the elbow until the arm is long. Pause, then lower under control."),

    # ---- Quads -------------------------------------------------------------
    E("barbell-back-squat", "quads", "barbell", "compound", False, 3,
      "Barbell Back Squat", "Agachamento Livre", "Sentadilla con Barra", "Squat Barre",
      "Back Squat", "glutes;hamstrings;abs", "front-squat;hack-squat",
      "Brace the trunk, sit the hips between the heels, and keep the knees tracking over the toes. Stand up smoothly without letting the hips shoot up first."),
    E("front-squat", "quads", "barbell", "compound", False, 3,
      "Front Squat", "Agachamento Frontal", "Sentadilla Frontal", "Squat Frontal",
      "", "glutes;abs", "barbell-back-squat;hack-squat",
      "Keep the elbows high and the chest tall, descend with the bar over the mid-foot, and drive up without letting the elbows drop."),
    E("hack-squat", "quads", "machine", "compound", False, 1,
      "Hack Squat", "Hack Squat", "Hack Squat", "Hack Squat",
      "Machine Hack Squat", "glutes", "leg-press;barbell-back-squat",
      "Keep the whole back on the pad, descend until the thighs are at least parallel, and push through the mid-foot without locking the knees at the top."),
    E("leg-press", "quads", "machine", "compound", False, 1,
      "45-Degree Leg Press", "Leg Press 45 Graus", "Prensa de Piernas 45", "Presse à Cuisses 45",
      "Leg Press", "glutes;hamstrings", "hack-squat;leg-extension",
      "Keep the lower back flat against the pad, lower until the knees reach a comfortable depth, and stop the press just short of locking out."),
    E("leg-extension", "quads", "machine", "isolation", False, 1,
      "Leg Extension", "Cadeira Extensora", "Extensión de Cuádriceps", "Leg Extension",
      "Quad Extension", "", "leg-press",
      "Line the knee up with the machine pivot, extend until the legs are almost straight, and lower slowly without letting the stack rest between reps."),
    E("dumbbell-walking-lunge", "quads", "dumbbell", "compound", True, 2,
      "Dumbbell Walking Lunge", "Afundo Caminhando com Halteres", "Zancada Caminando con Mancuernas", "Fente Marchée aux Haltères",
      "Walking Lunge", "glutes;hamstrings", "bulgarian-split-squat;dumbbell-step-up",
      "Take a long step, lower the back knee toward the floor with the torso upright, and push through the front heel into the next step."),
    E("bulgarian-split-squat", "quads", "dumbbell", "compound", True, 2,
      "Bulgarian Split Squat", "Agachamento Búlgaro", "Sentadilla Búlgara", "Squat Bulgare",
      "Rear-Foot Elevated Split Squat", "glutes", "dumbbell-walking-lunge;dumbbell-step-up",
      "Rest the rear foot on a bench and keep most of the weight on the front leg. Descend straight down and drive up without pushing off the back foot."),
    E("dumbbell-step-up", "quads", "dumbbell", "compound", True, 2,
      "Dumbbell Step-Up", "Step-Up com Halteres", "Subida al Cajón con Mancuernas", "Montée sur Banc aux Haltères",
      "Step-Up", "glutes;hamstrings", "dumbbell-walking-lunge;bulgarian-split-squat",
      "Place the whole foot on a knee-height box, stand up through the top leg without swinging the free leg, and lower slowly to the floor."),
    E("smith-machine-squat", "quads", "smith-machine", "compound", False, 1,
      "Smith Machine Squat", "Agachamento no Smith", "Sentadilla en Multipower", "Squat à la Smith Machine",
      "Smith Squat", "glutes", "hack-squat;leg-press",
      "Set the bar just below the shoulders, keep the feet slightly forward, and sit down until the thighs are parallel before driving back up."),

    # ---- Hamstrings --------------------------------------------------------
    E("barbell-rdl", "hamstrings", "barbell", "compound", False, 3,
      "Barbell Romanian Deadlift", "Stiff com Barra", "Peso Muerto Rumano con Barra", "Soulevé de Terre Roumain",
      "RDL;Romanian Deadlift", "glutes;back", "dumbbell-rdl;seated-leg-curl",
      "Push the hips straight back with a neutral spine, let the bar slide along the thighs, and stop at the first strong hamstring stretch. Stand up by driving the hips forward."),
    E("dumbbell-rdl", "hamstrings", "dumbbell", "compound", True, 2,
      "Dumbbell Romanian Deadlift", "Stiff com Halteres", "Peso Muerto Rumano con Mancuernas", "Soulevé de Terre Roumain aux Haltères",
      "DB RDL", "glutes", "barbell-rdl;lying-leg-curl",
      "Keep the dumbbells close to the legs, hinge with the knees softly bent, and reverse the movement as soon as the hamstrings reach their limit."),
    E("seated-leg-curl", "hamstrings", "machine", "isolation", False, 1,
      "Seated Leg Curl", "Cadeira Flexora", "Curl Femoral Sentado", "Leg Curl Assis",
      "Leg Curl", "", "lying-leg-curl",
      "Clamp the thigh pad down, curl the heels under the seat, and lower under control without letting the hips lift."),
    E("lying-leg-curl", "hamstrings", "machine", "isolation", False, 1,
      "Lying Leg Curl", "Mesa Flexora", "Curl Femoral Tumbado", "Leg Curl Allongé",
      "Prone Leg Curl", "", "seated-leg-curl",
      "Keep the hips pressed into the bench, curl the heels toward the glutes, and stop the return while the hamstrings are still loaded."),
    E("nordic-hamstring-curl", "hamstrings", "bodyweight", "isolation", True, 2,
      "Nordic Hamstring Curl", "Flexão Nórdica", "Curl Nórdico", "Curl Nordique",
      "Nordic Curl", "", "seated-leg-curl",
      "Anchor the ankles, keep the hips extended, and lower the torso as slowly as possible before catching yourself with the hands."),
    E("barbell-good-morning", "hamstrings", "barbell", "compound", False, 3,
      "Barbell Good Morning", "Good Morning com Barra", "Buenos Días con Barra", "Good Morning à la Barre",
      "Good Morning", "glutes;back", "barbell-rdl",
      "Place the bar on the upper back, hinge with the knees slightly bent, and stop when the torso is near parallel. Keep the spine neutral the whole way."),
    E("kettlebell-swing", "hamstrings", "kettlebell", "compound", True, 2,
      "Kettlebell Swing", "Swing com Kettlebell", "Swing con Pesa Rusa", "Swing à la Kettlebell",
      "KB Swing", "glutes;quads;abs", "barbell-rdl;cable-pull-through",
      "Hike the bell back between the legs, snap the hips forward to float it to chest height, and let it return without turning the swing into a squat."),
    E("cable-pull-through", "hamstrings", "cable", "compound", False, 1,
      "Cable Pull-Through", "Pull-Through no Cabo", "Pull-Through en Polea", "Pull-Through à la Poulie",
      "", "glutes", "kettlebell-swing;barbell-rdl",
      "Face away from the stack with the rope between the legs, hinge until the hamstrings load, and stand by squeezing the glutes forward."),

    # ---- Glutes ------------------------------------------------------------
    E("barbell-hip-thrust", "glutes", "barbell", "compound", False, 2,
      "Barbell Hip Thrust", "Elevação Pélvica com Barra", "Empuje de Cadera con Barra", "Hip Thrust à la Barre",
      "Hip Thrust", "hamstrings;abs", "glute-bridge;cable-glute-kickback",
      "Rest the shoulder blades on the bench, tuck the chin, and drive the hips up until the torso is level. Squeeze the glutes at the top instead of arching the lower back."),
    E("glute-bridge", "glutes", "bodyweight", "isolation", True, 1,
      "Glute Bridge", "Ponte de Glúteos", "Puente de Glúteos", "Pont Fessier",
      "Bridge", "hamstrings", "barbell-hip-thrust",
      "Press the lower back gently into the floor, push the heels down, and lift the hips until the body forms one line. Pause, then lower slowly."),
    E("cable-glute-kickback", "glutes", "cable", "isolation", True, 1,
      "Cable Glute Kickback", "Coice de Glúteo no Cabo", "Patada de Glúteo en Polea", "Kickback Fessier à la Poulie",
      "Glute Kickback", "", "hip-abduction-machine",
      "Stand tall with a slight forward lean, extend the working leg back without arching the lower back, and squeeze the glute before returning."),
    E("hip-abduction-machine", "glutes", "machine", "isolation", False, 1,
      "Hip Abduction Machine", "Cadeira Abdutora", "Máquina de Abducción", "Machine d'Abduction",
      "Abductor Machine", "", "cable-glute-kickback",
      "Sit tall with the pads on the outer thighs, push the knees apart against the resistance, and return slowly without letting the plates slam."),
    E("sumo-deadlift", "glutes", "barbell", "compound", False, 3,
      "Sumo Deadlift", "Peso Morto Sumo", "Peso Muerto Sumo", "Soulevé de Terre Sumo",
      "", "quads;back;hamstrings", "barbell-deadlift",
      "Take a wide stance with the toes out, push the knees over the toes, and break the bar off the floor by driving the feet apart and the hips forward."),

    # ---- Calves ------------------------------------------------------------
    E("standing-calf-raise", "calves", "machine", "isolation", False, 1,
      "Standing Calf Raise", "Gémeos em Pé", "Elevación de Gemelos de Pie", "Mollets Debout",
      "Calf Raise", "", "seated-calf-raise;single-leg-calf-raise",
      "Let the heels drop into a full stretch, pause for a beat, and rise onto the toes without bouncing. Hold the top contraction for a second."),
    E("seated-calf-raise", "calves", "machine", "isolation", False, 1,
      "Seated Calf Raise", "Gémeos Sentado", "Elevación de Gemelos Sentado", "Mollets Assis",
      "Soleus Raise", "", "standing-calf-raise",
      "Keep the knees under the pad, lower the heels until the ankles are fully stretched, and press up slowly with the balls of the feet."),
    E("single-leg-calf-raise", "calves", "bodyweight", "isolation", True, 1,
      "Single-Leg Calf Raise", "Gémeos Unilateral", "Elevación de Gemelos a Una Pierna", "Mollet Unilatéral",
      "One-Leg Calf Raise", "", "standing-calf-raise",
      "Balance on the ball of one foot, lower the heel below the step for a full stretch, and rise until the ankle is fully extended."),
    E("donkey-calf-raise", "calves", "machine", "isolation", False, 1,
      "Donkey Calf Raise", "Gémeos Burro", "Elevación de Gemelos Donkey", "Mollets Donkey",
      "Bent-Over Calf Raise", "", "seated-calf-raise",
      "Hinge forward at the hips to lengthen the calves, keep the knees nearly straight, and press up through the toes with a full squeeze."),

    # ---- Abs ---------------------------------------------------------------
    E("hanging-knee-raise", "abs", "bodyweight", "isolation", True, 2,
      "Hanging Knee Raise", "Elevação de Joelhos Suspenso", "Elevación de Rodillas Colgado", "Relevé de Genoux Suspendu",
      "Knee Raise", "", "cable-crunch;reverse-crunch",
      "Hang with the shoulders active, curl the pelvis up to lift the knees toward the chest, and lower without swinging the legs."),
    E("cable-crunch", "abs", "cable", "isolation", False, 1,
      "Kneeling Cable Crunch", "Abdominal no Cabo", "Crunch en Polea", "Crunch à la Poulie",
      "Cable Crunch", "", "hanging-knee-raise;ab-wheel-rollout",
      "Kneel below the stack, keep the hips still, and curl the spine by pulling the elbows toward the thighs. Return only until the abs are stretched."),
    E("ab-wheel-rollout", "abs", "bodyweight", "compound", False, 2,
      "Ab Wheel Rollout", "Roda Abdominal", "Rueda Abdominal", "Roue Abdominale",
      "Ab Rollout", "shoulders;glutes", "cable-crunch;plank",
      "Start on the knees with a tucked pelvis, roll out only as far as the lower back can stay flat, and pull back with the abs rather than the arms."),
    E("plank", "abs", "bodyweight", "isolation", False, 1,
      "Plank", "Prancha", "Plancha", "Gainage",
      "Front Plank", "glutes;shoulders", "ab-wheel-rollout;dead-bug",
      "Stack the elbows under the shoulders, tuck the pelvis so the lower back is flat, and squeeze the glutes. Stop when the hips start to sag."),
    E("cable-pallof-press", "abs", "cable", "isolation", True, 1,
      "Cable Pallof Press", "Pallof Press no Cabo", "Pallof Press en Polea", "Pallof Press à la Poulie",
      "Pallof Press", "", "plank;dead-bug",
      "Stand side-on to the stack with the chest tall, press the handle straight out from the sternum, and resist the rotation instead of fighting it with the arms."),
    E("dead-bug", "abs", "bodyweight", "isolation", True, 1,
      "Dead Bug", "Dead Bug", "Dead Bug", "Dead Bug",
      "Deadbug", "", "plank;cable-pallof-press",
      "Press the lower back into the floor, lower one arm and the opposite leg slowly, and stop before the ribs flare or the back lifts."),
    E("reverse-crunch", "abs", "bodyweight", "isolation", False, 1,
      "Reverse Crunch", "Abdominal Reverso", "Crunch Inverso", "Crunch Inversé",
      "Leg Raise Crunch", "", "hanging-knee-raise",
      "Curl the pelvis toward the ribs instead of swinging the legs, lift until the lower back leaves the floor, and lower one vertebra at a time."),
]

# Default programs a client can copy on first run. They mirror the built-in
# templates the iOS app ships (`WorkoutTemplateProvider`): the same splits, day
# titles, exercise picks and prescriptions, so a copied program runs exactly
# like the template it came from. Days are (localized title and description,
# exercises), and each exercise entry is (authoring slug, sets, reps_min,
# reps_max, rir).
PROGRAMS = [
    {
        "id": 1,
        "locales": {
            "en": ("Upper / Lower 4\u00d7", "Two upper and two lower sessions a week, built around cables and machines for joints that prefer them."),
            "pt": ("Superior / Inferior 4\u00d7", "Duas s\u00e9ss\u00f5es de membros superiores e duas de membros inferiores por semana, assentes em cabos e m\u00e1quinas para articula\u00e7\u00f5es exigentes."),
            "es": ("Superior / Inferior 4\u00d7", "Dos sesiones de tren superior y dos de tren inferior por semana, basadas en poleas y m\u00e1quinas para articulaciones delicadas."),
            "fr": ("Haut / Bas 4\u00d7", "Deux s\u00e9ances haut et deux s\u00e9ances bas par semaine, construites autour des poulies et des machines."),
        },
        "days": [
            {
                "day_index": 1,
                "locales": {
                    "en": ("Upper Body A", "Horizontal press & row focus with joint-friendly cables & machines."),
                    "pt": ("Superior A", "Foco em empurra e remada horizontais com cabos e m\u00e1quinas amigos das articula\u00e7\u00f5es."),
                    "es": ("Superior A", "Enfoque en empuje y remo horizontales con poleas y m\u00e1quinas respetuosas con las articulaciones."),
                    "fr": ("Haut A", "Pouss\u00e9e et tirage horizontaux, avec des poulies et machines respectueuses des articulations."),
                },
                "exercises": [
                    ("machine-chest-press", 3, 8, 12, 1),
                    ("chest-supported-row", 3, 8, 12, 1),
                    ("cable-lateral-raise", 3, 10, 15, 1),
                    ("lat-pulldown-neutral", 2, 8, 12, 1),
                    ("cable-triceps-pushdown", 2, 10, 12, 1),
                    ("incline-dumbbell-curl", 2, 8, 12, 1),
                ],
            },
            {
                "day_index": 2,
                "locales": {
                    "en": ("Lower Body A", "Quad machine compound & knee-sparing hamstring curl priority."),
                    "pt": ("Inferior A", "Composto de m\u00e1quina para quadriceps e prioridade a curl femoral que poupa os joelhos."),
                    "es": ("Inferior A", "Compuesto de m\u00e1quina para cu\u00e1driceps y prioridad a curl femoral que cuida las rodillas."),
                    "fr": ("Bas A", "Mouvement compos\u00e9 \u00e0 la machine pour les quadriceps et curl ischio-jambiers respectueux du genou."),
                },
                "exercises": [
                    ("seated-leg-curl", 3, 8, 12, 1),
                    ("hack-squat", 3, 6, 10, 1),
                    ("leg-press", 2, 10, 12, 1),
                    ("standing-calf-raise", 3, 10, 15, 1),
                    ("hanging-knee-raise", 2, 10, 15, 1),
                ],
            },
            {
                "day_index": 3,
                "locales": {
                    "en": ("Upper Body B", "Incline pressing, vertical pulldown and shoulder machine work."),
                    "pt": ("Superior B", "Supino inclinado, puxada vertical e trabalho de ombro na m\u00e1quina."),
                    "es": ("Superior B", "Press inclinado, jal\u00f3n vertical y trabajo de hombro en m\u00e1quina."),
                    "fr": ("Haut B", "D\u00e9velopp\u00e9 inclin\u00e9, tirage vertical et travail d'\u00e9paules \u00e0 la machine."),
                },
                "exercises": [
                    ("incline-dumbbell-press", 3, 8, 12, 1),
                    ("seated-cable-row", 3, 8, 12, 1),
                    ("machine-shoulder-press", 3, 8, 12, 1),
                    ("machine-chest-press", 2, 10, 15, 1),
                    ("cable-preacher-curl", 2, 10, 12, 1),
                    ("overhead-cable-triceps-extension", 2, 10, 12, 1),
                ],
            },
            {
                "day_index": 4,
                "locales": {
                    "en": ("Lower Body B", "Hinge and quad extension with posterior chain emphasis."),
                    "pt": ("Inferior B", "Dobradi\u00e7a de quadril e extens\u00e3o com \u00eanfase na cadeia posterior."),
                    "es": ("Inferior B", "Bisagra de cadera y extensi\u00f3n con \u00e9nfasis en la cadena posterior."),
                    "fr": ("Bas B", "Bascule de hanche et extension, avec un accent sur la cha\u00eene post\u00e9rieure."),
                },
                "exercises": [
                    ("dumbbell-rdl", 3, 8, 12, 1),
                    ("leg-press", 3, 8, 12, 1),
                    ("lying-leg-curl", 2, 10, 12, 1),
                    ("leg-extension", 2, 12, 15, 1),
                    ("seated-calf-raise", 3, 12, 15, 1),
                    ("cable-crunch", 2, 12, 15, 1),
                ],
            },
        ],
    },
    {
        "id": 2,
        "locales": {
            "en": ("Full Body 3\u00d7", "Three alternating full-body sessions with a squat, a press and a pull every time."),
            "pt": ("Corpo Inteiro 3\u00d7", "Tr\u00eas sess\u00f5es alternadas de corpo inteiro com um agachamento, um empurra e um puxa em cada treino."),
            "es": ("Cuerpo Completo 3\u00d7", "Tres sesiones alternas de cuerpo completo con una sentadilla, un empuje y un tir\u00f3n en cada entrenamiento."),
            "fr": ("Corps Entier 3\u00d7", "Trois s\u00e9ances altern\u00e9es de corps entier avec une flexion, une pouss\u00e9e et un tirage \u00e0 chaque fois."),
        },
        "days": [
            {
                "day_index": 1,
                "locales": {
                    "en": ("Full Body A", "Balanced whole-body stimulus with primary machine & cable builders."),
                    "pt": ("Corpo Inteiro A", "Est\u00edmulo equilibrado de corpo inteiro com os principais exerc\u00edcios de m\u00e1quina e cabo."),
                    "es": ("Cuerpo Completo A", "Est\u00edmulo equilibrado de cuerpo completo con los principales ejercicios de m\u00e1quina y polea."),
                    "fr": ("Corps Entier A", "Stimulus \u00e9quilibr\u00e9 du corps entier avec les principaux mouvements \u00e0 la machine et \u00e0 la poulie."),
                },
                "exercises": [
                    ("machine-chest-press", 3, 8, 12, 1),
                    ("chest-supported-row", 3, 8, 12, 1),
                    ("hack-squat", 3, 6, 10, 1),
                    ("seated-leg-curl", 2, 8, 12, 1),
                    ("cable-lateral-raise", 2, 10, 15, 1),
                ],
            },
            {
                "day_index": 2,
                "locales": {
                    "en": ("Full Body B", "Incline chest, vertical pulling and posterior chain hinge focus."),
                    "pt": ("Corpo Inteiro B", "Peito inclinado, puxada vertical e foco na dobradi\u00e7a da cadeia posterior."),
                    "es": ("Cuerpo Completo B", "Pecho inclinado, tir\u00f3n vertical y enfoque en la bisagra de la cadena posterior."),
                    "fr": ("Corps Entier B", "Pectoraux inclin\u00e9s, tirage vertical et accent sur la bascule de la cha\u00eene post\u00e9rieure."),
                },
                "exercises": [
                    ("incline-dumbbell-press", 3, 8, 12, 1),
                    ("lat-pulldown-neutral", 3, 8, 12, 1),
                    ("dumbbell-rdl", 3, 8, 12, 1),
                    ("leg-press", 2, 10, 12, 1),
                    ("cable-triceps-pushdown", 2, 10, 12, 1),
                ],
            },
            {
                "day_index": 3,
                "locales": {
                    "en": ("Full Body C", "Shoulder press, cable rowing and leg specialization."),
                    "pt": ("Corpo Inteiro C", "Desenvolvimento de ombros, remada no cabo e especializa\u00e7\u00e3o de pernas."),
                    "es": ("Cuerpo Completo C", "Press de hombros, remo en polea y especializaci\u00f3n de piernas."),
                    "fr": ("Corps Entier C", "D\u00e9velopp\u00e9 \u00e9paules, tirage \u00e0 la poulie et sp\u00e9cialisation des jambes."),
                },
                "exercises": [
                    ("machine-shoulder-press", 3, 8, 12, 1),
                    ("seated-cable-row", 3, 8, 12, 1),
                    ("leg-press", 3, 8, 12, 1),
                    ("lying-leg-curl", 2, 10, 12, 1),
                    ("incline-dumbbell-curl", 2, 8, 12, 1),
                ],
            },
        ],
    },
    {
        "id": 3,
        "locales": {
            "en": ("Legs / Push / Pull / Lower / Upper 5\u00d7", "Five days rotating through a leg session, push, pull, a second lower day and an upper-body day."),
            "pt": ("Pernas / Empurra / Puxa / Inferior / Superior 5\u00d7", "Cinco dias em rota\u00e7\u00e3o: pernas, empurra, puxa, um segundo dia inferior e um dia superior."),
            "es": ("Piernas / Empuje / Tir\u00f3n / Inferior / Superior 5\u00d7", "Cinco d\u00edas en rotaci\u00f3n: piernas, empuje, tir\u00f3n, un segundo d\u00eda inferior y un d\u00eda superior."),
            "fr": ("Jambes / Pouss\u00e9e / Tirage / Bas / Haut 5\u00d7", "Cinq jours en rotation : jambes, pouss\u00e9e, tirage, un second jour bas et un jour haut."),
        },
        "days": [
            {
                "day_index": 1,
                "locales": {
                    "en": ("Legs", "Quad-dominant leg session with hamstring work and calves."),
                    "pt": ("Pernas", "Sess\u00e3o de pernas dominante de quadriceps, com posteriores e g\u00e9meos."),
                    "es": ("Piernas", "Sesi\u00f3n de piernas dominante de cu\u00e1driceps, con isquiotibiales y gemelos."),
                    "fr": ("Jambes", "S\u00e9ance jambes dominante quadriceps, avec ischio-jambiers et mollets."),
                },
                "exercises": [
                    ("leg-extension", 3, 8, 12, 1),
                    ("seated-leg-curl", 3, 8, 12, 1),
                    ("leg-press", 3, 6, 10, 1),
                    ("seated-calf-raise", 3, 8, 12, 1),
                    ("lying-leg-curl", 3, 8, 12, 1),
                    ("hack-squat", 3, 6, 10, 1),
                ],
            },
            {
                "day_index": 2,
                "locales": {
                    "en": ("Push", "Machine chest and shoulder pressing, chest isolation and triceps."),
                    "pt": ("Empurra", "Empurra de peito e ombro na m\u00e1quina, isolamento de peito e tr\u00edceps."),
                    "es": ("Empuje", "Empuje de pecho y hombro en m\u00e1quina, aislamiento de pecho y tr\u00edceps."),
                    "fr": ("Pouss\u00e9e", "Pouss\u00e9e poitrine et \u00e9paules \u00e0 la machine, isolation des pectoraux et triceps."),
                },
                "exercises": [
                    ("cable-chest-fly", 3, 8, 12, 1),
                    ("reverse-pec-deck", 3, 10, 15, 1),
                    ("overhead-cable-triceps-extension", 3, 8, 12, 1),
                    ("machine-chest-press", 3, 6, 10, 1),
                    ("machine-shoulder-press", 3, 6, 10, 1),
                    ("cable-triceps-pushdown", 3, 8, 12, 1),
                    ("incline-dumbbell-press", 3, 10, 15, 1),
                    ("cable-lateral-raise", 3, 10, 15, 1),
                    ("skull-crusher", 3, 8, 12, 1),
                ],
            },
            {
                "day_index": 3,
                "locales": {
                    "en": ("Pull", "Back width, supported rowing, cable pullovers, biceps and abs."),
                    "pt": ("Puxa", "Largura de costas, remada apoiada, pullover no cabo, b\u00edceps e abdominais."),
                    "es": ("Tir\u00f3n", "Amplitud de espalda, remo apoyado, pullover en polea, b\u00edceps y abdominales."),
                    "fr": ("Tirage", "Largeur du dos, tirage soutenu, pull-over \u00e0 la poulie, biceps et abdos."),
                },
                "exercises": [
                    ("lat-pulldown-neutral", 3, 6, 10, 1),
                    ("cable-preacher-curl", 3, 8, 12, 1),
                    ("straight-arm-pulldown", 3, 8, 12, 1),
                    ("cable-bayesian-curl", 3, 8, 12, 1),
                    ("seated-cable-row", 3, 6, 10, 1),
                    ("hammer-curl", 3, 8, 12, 1),
                    ("hanging-knee-raise", 3, 10, 15, 1),
                    ("cable-crunch", 2, 10, 15, 1),
                ],
            },
            {
                "day_index": 4,
                "locales": {
                    "en": ("Lower Body", "Second leg session emphasizing leg press, hamstrings and calves."),
                    "pt": ("Inferior", "Segunda sess\u00e3o de pernas com \u00eanfase em leg press, posteriores e g\u00e9meos."),
                    "es": ("Inferior", "Segunda sesi\u00f3n de piernas con \u00e9nfasis en prensa, isquiotibiales y gemelos."),
                    "fr": ("Bas", "Deuxi\u00e8me s\u00e9ance jambes ax\u00e9e sur la presse, les ischio-jambiers et les mollets."),
                },
                "exercises": [
                    ("leg-extension", 3, 8, 12, 1),
                    ("seated-leg-curl", 3, 8, 12, 1),
                    ("leg-press", 3, 6, 10, 1),
                    ("seated-calf-raise", 3, 8, 12, 1),
                    ("lying-leg-curl", 3, 8, 12, 1),
                    ("hack-squat", 3, 6, 10, 1),
                ],
            },
            {
                "day_index": 5,
                "locales": {
                    "en": ("Upper Body", "Upper-body volume with chest, rear delts, back, shoulders and arms."),
                    "pt": ("Superior", "Volume de membros superiores com peito, deltoides posteriores, costas, ombros e bra\u00e7os."),
                    "es": ("Superior", "Volumen de tren superior con pecho, deltoides posteriores, espalda, hombros y brazos."),
                    "fr": ("Haut", "Volume du haut du corps : pectoraux, delto\u00efdes post\u00e9rieurs, dos, \u00e9paules et bras."),
                },
                "exercises": [
                    ("cable-chest-fly", 3, 8, 12, 1),
                    ("reverse-pec-deck", 3, 10, 15, 1),
                    ("straight-arm-pulldown", 3, 8, 12, 1),
                    ("overhead-cable-triceps-extension", 3, 8, 12, 1),
                    ("cable-bayesian-curl", 3, 8, 12, 1),
                    ("machine-chest-press", 3, 6, 10, 1),
                    ("machine-shoulder-press", 4, 6, 10, 1),
                    ("lat-pulldown-neutral", 3, 6, 10, 1),
                    ("cable-triceps-pushdown", 3, 8, 12, 1),
                    ("hammer-curl", 3, 8, 12, 1),
                ],
            },
        ],
    },
]


def build():
    ids = {}
    for index, ex in enumerate(EXERCISES, start=1):
        assert ex["slug"] not in ids, ex["slug"]
        ids[ex["slug"]] = index

    for ex in EXERCISES:
        assert ex["muscle"] in MUSCLES, ex["slug"]
        assert set(ex["locales"]) == {"en", "pt", "es", "fr"}, ex["slug"]
        assert ex["joint_tier"] in (1, 2, 3), ex["slug"]
        assert ex["mechanic"] in ("compound", "isolation"), ex["slug"]
        assert isinstance(ex["can_unilateral"], bool), ex["slug"]
        for secondary in ex["secondary"]:
            assert secondary in MUSCLES, (ex["slug"], secondary)
            assert secondary != ex["muscle"], ex["slug"]
        for alt in ex["alternatives"]:
            assert alt in ids, (ex["slug"], alt)
            assert alt != ex["slug"], ex["slug"]

    exercises = []
    for ex in EXERCISES:
        exercises.append({
            "id": ids[ex["slug"]],
            "muscle": ex["muscle"],
            "equipment": ex["equipment"],
            "mechanic": ex["mechanic"],
            "can_unilateral": ex["can_unilateral"],
            "joint_tier": ex["joint_tier"],
            "form_cue": ex["form_cue"],
            "locales": ex["locales"],
            "aliases": ex["aliases"],
            "secondary_muscles": ex["secondary"],
            "alternatives": [ids[alt] for alt in ex["alternatives"]],
        })

    programs = []
    for program in PROGRAMS:
        assert set(program["locales"]) == {"en", "pt", "es", "fr"}, program["id"]
        days = []
        for day in program["days"]:
            assert set(day["locales"]) == {"en", "pt", "es", "fr"}, program["id"]
            entries = []
            for order, (slug, sets, reps_min, reps_max, rir) in enumerate(
                day["exercises"], start=1
            ):
                assert slug in ids, (program["id"], slug)
                assert 1 <= sets <= 10, slug
                assert 1 <= reps_min <= reps_max <= 50, slug
                assert 0 <= rir <= 4, slug
                entries.append({
                    "exercise_id": ids[slug],
                    "target_sets": sets,
                    "target_reps_min": reps_min,
                    "target_reps_max": reps_max,
                    "default_rir": rir,
                    "exercise_order": order,
                })
            days.append({
                "day_index": day["day_index"],
                "locales": {
                    locale: {
                        "name": values[0],
                        "description": values[1],
                    }
                    for locale, values in day["locales"].items()
                },
                "exercises": entries,
            })
        programs.append({
            "id": program["id"],
            "locales": {
                locale: {
                    "name": values[0],
                    "description": values[1],
                }
                for locale, values in program["locales"].items()
            },
            "days": days,
        })

    return {"exercises": exercises, "programs": programs}


if __name__ == "__main__":
    target = Path(__file__).resolve().parent.parent / "data" / "seed.json"
    payload = build()
    target.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n")
    print(
        f"wrote {target} ({len(payload['exercises'])} exercises, "
        f"{len(payload['programs'])} programs)"
    )
