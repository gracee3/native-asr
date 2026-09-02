# Project Tromso
## Bootcamp Guide: Transcribing Bodycam Audio

**Before you start:**  
Keep this guide open while you work. When in doubt on a specific rule, come back here — most questions are answered in the "Spoken vs. Written Form" and "Word-Level Rules" sections below.

---

## 1. What Is This Project?

You'll be transcribing audio from body-worn cameras (BWC) — the cameras police officers wear on their uniforms. Your transcriptions, if you pass this bootcamp and join the project, will be used to train and test the client's automatic speech recognition (ASR) software — the technology that turns spoken audio into text (think of how voice-to-text on a phone works, but purpose-built for this use case). Accurate, human-made transcripts are what teach that software to understand real-world police audio.

### Quick Definitions
* **ASR (Automatic Speech Recognition):** software that converts spoken audio into text.
* **BWC (Body-Worn Camera):** a camera/microphone worn by an officer that records audio and video.
* **Verbatim:** word-for-word, exactly as spoken — nothing cleaned up or left out.
* **Segment:** one chunk of transcript with its own start time, end time, speaker label, and text (see Section 9).

### What Makes This Audio Hard
This is real-world police audio, not a studio recording — expect it to be messy. Common conditions you'll run into:
* Multiple people talking at once — officers, bystanders, and radio dispatch
* Police radio transmissions mixed in with live, in-room speech outdoors (street noise, traffic) and echoey indoor spaces
* Extreme volume swings — some parts very loud (even clipping/distorting), others very quiet
* Constant profanity, which must be transcribed in full — never censored
* Police codes, abbreviations, and jargon (see the reference tables in Section 11)
* Speech speed ranging from rapid, high-stress exchanges to slow routine chat

---

## 2. The Golden Rules
These apply everywhere in this project. Everything else in this guide is detail.

* **Transcribe every word that is spoken** — verbatim, including "uh," "um," false starts, restarts, partial words, and filler words like "yeah," "okay," "alright."
* **Never skip or leave gaps when transcribing speech.** If you're unsure of a word, give your best guess and bracket it with `"(())"` — do not leave it blank.
* **Never censor profanity or other offensive speech** — transcribe it in full.
* **Don't create a segment for silence.** If there's no audible speech and no notable sounds, skip that stretch of audio entirely.
* **Cut-off words get a hyphen** at the point they're interrupted — e.g., `"but-"`, `"was go-"` — but only when the word is genuinely cut off, not just trailing off.

---

## 3. Handling Difficult Audio
You will hit unclear audio often. Here's the process:
* Listen at least 3 times before deciding a word can't be made out.
* **Always write your best guess.** Tags like `[unintelligible]` or `[inaudible]` are not allowed (see Section 10.3 for the full list of banned placeholders).
* Instead, transcribe it with your best guess and bracket it with double parentheses. For example, *"ees gono right cutimoff"* might be transcribed as `"((he's going right cut him off))"` (without the quotation marks). This rule applies to both spoken and written forms.

---

## 4. Spoken Form vs. Written Form
This is the single most important concept in this guide — part of your role is to deliver two versions of the same transcript. Read this section carefully.

**In one sentence:**  
*Spoken form* is the raw, almost-no-punctuation version. *Written form* is the same words corrected with normal grammar and punctuation. Both are always word-for-word verbatim — they just differ in formatting.

### Spoken Form
* No punctuation except: apostrophes, hyphens, question marks, and the periods used between letters in a spelled-out sequence (see Section 5).
* Only capitalize the first letter of a new sentence/statement, and proper nouns. Do not capitalize after a tag like `[gunshot]` — treat it as if the tag isn't there for capitalization purposes.
* No commas for pauses, no periods to end a sentence. The only end-of-sentence punctuation allowed is a question mark, used for rising intonation.
* Numbers are spelled out as words.
* Use a question mark whenever the speaker's tone rises at the end, even if what they said isn't grammatically a question.

> **Example:** Yep [gunshot] That's him Police [gunshot] put your hands up You got a weapon? I'm at c. i. t. twenty-two Elm Street ten four

### Written Form
* Standard American English grammar, capitalization, and punctuation throughout.
* Still 100% verbatim — you're formatting the same words, not rewording them.

> **Same example in written form:** Yep. [gunshot] That's him. Police! [gunshot] Put your hands up! You got a weapon? I'm at CIT, 322 Elm Street. 10-4.

---

## 5. Word-Level Spelling Rules
These apply to both spoken and written form.

* **Dictionary of record:** American Heritage Dictionary, US spelling. If a word has multiple accepted spellings, use whichever one the dictionary lists first.
* **Homophones (words that sound alike):** pick whichever spelling fits the context — e.g., "there" vs. "their".
* **Names:** use a standard/common spelling and stay consistent for that person throughout the file. If more than one common spelling exists, any is fine.
* **"OK":** always spell it `"ok"`, not `"okay"`.
* **Location names:** use the standard local spelling (this data is Chicago-area) — double-check street, neighborhood, or place names you're unsure of.
* **Mispronounced/accented words:** normalize to the standard dictionary spelling — e.g., "libary" becomes "library."
* **Stretched sounds:** don't add extra letters — "haaaate" becomes "hate," "nooo" becomes "no".
* **Acronyms said as a word:** write as one word — e.g., "nasa," "opec."
* **Abbreviations/units:** spell out in full exactly as spoken — don't shorten "miles per hour" to "mph" or "five hundred meters" to "500m."
* **Letter sequences (a spelled-out word, an initialism, or a single spoken letter):** lowercase, each letter followed by a period and a space — e.g., `"c. i. t."`, `"s. m. i. t. h."` (no period after a one-letter word like "a").
* **Mixed letters + numbers:** letters follow the rule above, numbers are spelled as words — e.g., `"a. b. c. three"`.
* **Contractions:** transcribe as spoken — "that's," "it's," "don't," "I'm." Never expand to "that is," etc.
* **Colloquial forms:** keep exactly as spoken — "gimme," "wanna," "ain't," "gotta," "lemme," "whatcha," "gonna." If the American Heritage Dictionary lists an informal form, it's fine to use as-is.

---

## 6. Punctuation & Numbers (Written Form)

### Commas (Written Form Only)
* Introductory words at the start of a sentence get a comma after them — "Well," "Ok," etc.
* Direct address: if a speaker says someone's name, set it off with commas.
* Self-corrections: use a comma to separate a false start from the correction.

| Spoken Form | Written Form |
| :--- | :--- |
| well i think so | Well, I think so. |
| get directions to the to the hotel | Get directions to the, to the hotel. |
| mom can you hear me | Mom, can you hear me? |

### Numbers, Dates, Times (Written Form)
* Write numbers as digits in written form (spelled out in spoken form, per Section 4).
* Never abbreviate a fully pronounced word: "miles per hour" not "mph," "doctor" not "Dr.," "mister" not "Mr."
* Law enforcement codes stay in digit form: "10-4," "10-1" — never "ten four" or "ten one."
* Dates: `"March 10th, 2025"`. Times: `"3:30 PM"`. Currency: `"$500"`.
* General numbers: spell out zero through nine ("three people," "two blocks north"); use digits for 10 and up ("15 minutes," "20 rounds").

### Addresses
Always transcribe in digit form, with the street name capitalized:
* "1800 South Ridgeway" (not "eighteen hundred South Ridgeway")
* "3800 block of Flournoy" (not "thirty-eight hundred block of Flournoy")
* "311 West Division" (not "three eleven West Division")
* If an address repeats in the same file, transcribe it consistently. If you're not sure of a street name, listen to every instance in the file and go with whichever is clearest.

### Phone Numbers & Numerical Sequences
* A clear phone number: use the standard hyphenated format — e.g., `555-1234`.
* Otherwise, separate each digit with a space; a comma may mark a pause — e.g., `"5 5 5, 1 2 3 4."`

| Spoken Form | Written Form |
| :--- | :--- |
| my number is five five five one two three four | My number is 555-1234. |
| the code is five five five one two three four | The code is 5551234. |

### The Letter "O" vs. the Digit "0"
Spoken "o" can mean the letter O or the digit 0 — use context to decide:

| Context | Spoken | Written |
| :--- | :--- | :--- |
| Phone number / numeric sequence | my number is five o five... | My number is 505-1234. ("o" = 0) |
| Address / route number | take route o two | Take route 02. ("o" = 0) |
| Spelling a word/name | my name is spelled john | My name is spelled JOHN. ("o" = letter O) |

---

## 7. Tagging Non-Speech Sounds
Tag a notable sound only when it's isolated from speech, or between groups of words from a speaker (roughly within 200 milliseconds of the speech boundary). If a sound overlaps continuously with speech — like a siren wailing through a whole sentence — don't tag it. Speech always takes priority over sound tags.

| Tag | Description |
| :--- | :--- |
| `[gunshot]` | Gunfire |
| `[siren]` | Police, ambulance, or fire siren |
| `[radio]` | Radio transmission too distorted to transcribe. If audible, transcribe it normally instead and give it a numbered speaker label. |
| `[beeps]` | Electronic tones from radio, bodycam, or vehicle equipment |
| `[wind]` | Wind noise |
| `[traffic]` | Vehicle or traffic noise |
| `[door]` | Door opening, closing, or slamming |
| `[dog_barking]` | Dog barking |
| `[scream]` | Screaming/yelling where words aren't discernible and it doesn't overlap other speech |
| `[taser_deployment]` | Taser deployment sound |
| `[other: description]` | Any other genuinely notable sound not covered above. Do not use this for minor noises like coughs, sneezes, laughter, sighs, yawns, cries, or throat-clearing and don't create a segment at all if a sound isn't notable. |

### Non-Lexical Vocal Sounds
Backchannels and filled pauses have no standard spelling — always use these normalized spellings (spell out anything not listed phonetically):

| Sound / Intent | Write it as |
| :--- | :--- |
| Agreeing/listening, mouth closed | `mhm` |
| Agreeing/listening, mouth open | `uh-huh` |
| Thinking/considering | `hmm` |
| Short hesitation (open vowel) | `uh` |
| Hesitation, closed lip (nasal) | `um` |
| Disagreeing, mouth closed | `mm-mm` |
| Disagreeing, mouth open | `nuh-uh` |
| Surprise/realization (rhymes with "owe") | `oh` |
| Excitement/impressed (rhymes with "food") | `ooh` |

---

## 8. Speaker Labels & Roles
* Assign each distinct speaker a label — `Speaker_1`, `Speaker_2`, `Speaker_3`, and so on — in the order they first appear. The same person keeps the same label for the whole file.
* If you cannot tell speakers apart (e.g., distant voices in a crowd), use `person_unknown`; if someone recognizably speaks multiple times within a clip but you cannot determine their role, use the `"role_unknown"` role (see below).
* Radio dispatch voices get a numbered speaker label too, just like any in-person speaker; use the `"radio"` role for these voices (see below).
* In addition to the label, assign a role — but only when the audio clearly supports it. If it's not clear, use `role_unknown`; don't guess. A role applies to everything that speaker says. If it only becomes clear later in the file, go back and update their earlier segments too. When torn between two roles, pick the less specific one (civilian or role_unknown).

| Role | Use When |
| :--- | :--- |
| **officer** | Law enforcement, including the camera wearer. Evidence: self-identification, giving commands, call signs, or speaking over police radio. |
| **radio** | A voice heard over the radio channel, identified by its audio signature. You don't need to determine if it's dispatch or another unit. |
| **medic** | Acting as a medical responder — e.g., identifying as EMS or giving medical instructions. |
| **firefighter** | Fire department member acting in a fire suppression or rescue capacity. |
| **civilian** | A member of the public who isn't a responder; this can include someone who is being arrested by the police officers in the clip. |
| **role_unknown** | Role isn't clearly evidenced in the audio. |

---

## 9. Segments & Timing

### Segment Boundaries
* Start a new segment at each: speaker change, pause longer than 1 second, or isolated non-speech sound event.
* Every segment needs a start time, end time, speaker label, and transcript text. Timestamps must be accurate to the start and end of a speech event within 100 milliseconds.

### Overlapping Speech
* When two or more people talk at once, give each speaker their own segment with its actual start and end time.
* If one speaker is hard to hear because of the overlap, still give your best-guess transcription for every audible speaker.

---

## 10. Quality Bar

### 10.1 Accuracy Target
* **Word-level accuracy:** 90% or higher (with exceptions made for very unclear speech — remember to give your best guess and enclose your guess in double parentheses).
* **Timestamps:** within 100 milliseconds of the actual speech boundary.
* **Speaker labels:** consistent for each person throughout the file.

### 10.2 Challenges to Expect
* Radio transmissions overlapping live speech — transcribe both when audible.
* Wind noise making speech intermittently hard to understand — best-guess it, don't skip it.
* Multiple people talking simultaneously — separate segment for each.
* Police jargon and codes ("10-4," "code 3," "Adam-12") — transcribe as heard (see Section 11).
* Very rapid speech during high-stress moments — remember, you can listen multiple times and slow playback down. Try to be as accurate as possible, but remember that you are allowed to give your best guess as well.

### 10.3 Prohibited Substitutions
You must always give a best-guess transcription. The placeholders below are never acceptable:

| Not Allowed | What To Do Instead |
| :--- | :--- |
| `[unintelligible]`, `[inaudible]`, `[indistinct]` | Transcribe your best guess |
| `[incomprehensible]`, `[not clear]` | Transcribe your best guess |
| `[no transcription needed/required]` | Use a sound event tag if one applies, or skip the region entirely only if it's truly silent |
| `[other: indistinct chatter]`, `[other: inaudible voice]` | Transcribe your best guess for any audible speech |
| `[other: foreign]` on English speech | Transcribe your best guess. Only use `[foreign]` for a confirmed non-English, non-Spanish language |
| Ellipses or dots as filler (`"....."`, `"Aaa...aaaa"`) | Transcribe the actual words or sounds heard |
| Meta-comments describing tone or intent | Transcribe the actual words spoken |
| No segment at all for a gap over 2 seconds with no speech or sound events | This is correct — don't force a segment where nothing is happening |

---

## 11. Law Enforcement Terminology Reference
*Officers identify themselves with a numeric callsign followed by a phonetic-alphabet name. The format is usually 3-4 digits plus a name. Always transcribe callsigns in digit form — e.g., "1160 David," never "eleven sixty David" or "one one six zero David."*  
*Important: This list is a starting reference, not a complete one. Please Google any terms you are unfamiliar with.*

### Radio Callsigns

| Example | Meaning |
| :--- | :--- |
| 1160 David | District 11, beat 60, unit type D |
| 955 Robert | District 9, sector 5, beat 5, unit type R |
| 925 Robert | District 9, sector 2, beat 5, unit type R |
| 361 David | District 3, beat 61, unit type D |
| 62 David | Beat 62, unit type D |

*Phonetic alphabet names used in callsigns:* Adam, Boy, Charlie, David, Edward, Frank, George, Henry, Ida, John, King, Lincoln, Mary, Nora, Ocean, Paul, Queen, Robert, Sam, Tom, Union, Victor, William, X-ray, Young, Zebra.

### Common Radio Codes (Chicago PD)
*CPD sometimes uses these differently from standard APCO definitions — use the CPD meaning.*

| Code | CPD Meaning |
| :--- | :--- |
| **10-1** | Police emergency / officer needs immediate backup |
| **10-4** | Acknowledged / understood |
| **10-7** | Out of service |
| **10-8** | In service / available |
| **10-9** | Repeat message |
| **10-20** | Location ("What's your 10-20?") |
| **10-21** | Call by telephone |
| **10-22** | Disregard / cancel |
| **10-23** | Arrived at scene |
| **10-33** | Emergency, officer needs assistance |
| **10-99** | Officer in distress |
| **10-86** / **10-96** | Prisoner in custody |
| **Code 3** | Emergency response (lights and sirens) |

### Other Common Abbreviations
*Transcribe these in uppercase, no spaces or periods.*

| Term | Meaning |
| :--- | :--- |
| **CIT** | Crisis Intervention Team (mental-health-trained officer) |
| **IFAK** | Individual First Aid Kit |
| **FDO** | Field Duty Officer |
| **ET** | Evidence Technician |
| **OEMC** | Office of Emergency Management and Communications (dispatch) |
| **UCR** | Uniform Crime Report code |
| **TAC** | Tactical Unit |
| **HBT** | Hostage Barricade Terrorist (SWAT) |
| **ShotSpotter** | Gunshot detection system |
| **RD** | Report number |
| **PDT** | Portable Data Terminal (police computer) |

### Common Terms

| Term | Meaning |
| :--- | :--- |
| **Squad** | Radio address for dispatch ("Hey squad, 10-1") |
| **Offender** | Suspect or perpetrator |
| **Holstered** | Weapon put away ("I'm holstered") |
| **Transport** | Moving a person, usually to hospital |
| **Perimeter** | Securing an area boundary |
| **Tape** | Crime scene tape used to secure a perimeter |
| **Scene secure** | Area is safe and controlled |
| **Bonafide** | Confirmed by police on scene ("bonafide shooting") |
| **Loud reports** | Gunshots heard by officers |
| **Zebra** | Person with a mental health disorder |
| **19-Paul** | Code to close out a call |
| **Ambo** | Ambulance / paramedics |
| **Hot (car)** | Stolen vehicle |
| **Beat** | Assigned patrol area within a district |
| **Zone** | Geographical area within a police district |
| **District** | Patrol area (Chicago has 22 districts) |
| **Area** | Larger grouping of districts (Area 1 through 5) |

---

## 12. Before You Submit: Quick Checklist
* [ ] Did I transcribe every audible word, including fillers and disfluencies?
* [ ] Did I avoid all banned placeholders (unintelligible, inaudible, etc.) and give a best guess instead?
* [ ] Are speaker labels consistent for each person throughout the file?
* [ ] Did I only tag sounds that are genuinely notable and isolated from speech?
* [ ] Are numbers, addresses, phone numbers, and radio codes formatted per the rules in Section 6?
* [ ] Is punctuation correct for the form I'm producing (minimal for spoken, full grammar for written)?
* [ ] Did I avoid guessing at a speaker's role when it isn't clearly evidenced?
