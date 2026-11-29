## This game is an Evžentura

- The participants move through floors (the game's segments) and talk to characters. Every
  character stands for a place: meeting them is visiting that place.
- Organizers play several characters each, one per floor (`played_by = "<organizer id>"` and
  `segment = "<floor id>"` on the person). Never give one organizer two characters on the same
  floor.
- A character open the whole game across floors has `segment = "all"`. A hint giver outside the
  game has `hints = true`; it may be a prop rather than a person played by someone.
- Moving to the next floor is the main puzzle of each floor: say what the participants must
  find out or bring to get there.
