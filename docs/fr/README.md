# Premiers pas {#first-steps}

Bienvenue dans Atomik Rack. Cette page vous mène d'un écran vide à un beat que vous pouvez exporter. Le reste du manuel (la table des matières à gauche, le champ de recherche en haut) explique chaque partie en détail.

## Ce que montre l'écran {#what-the-screen-shows}

- **L'écran de démarrage** apparaît à l'ouverture du programme. Il propose un nouveau morceau, les modèles (les premières mesures d'un genre, prêtes à être modifiées), vos morceaux récents et les morceaux d'exemple. Les deux boutons de la carte des visites guidées (Aide > Visite guidée et Aide > Visite du premier beat) vous font faire un morceau ou un beat pas à pas.
- **Le morceau** est une liste de pistes, chacune avec des clips sur une ligne de temps. La règle du haut compte les mesures ; le transport (lecture, arrêt, enregistrement, tempo) est dans la barre du haut.
- **Le rack** contient les instruments et les effets du morceau, avec leurs boutons et leurs câbles. Le **Mixer** (F5) montre un canal par piste, avec son niveau, son panoramique et ses effets.
- **L'explorateur** liste les sons, les patchs, les kits et les échantillons. Double-cliquez une ligne, ou glissez-la dans le morceau.

## Faire un premier beat {#make-a-first-beat}

1. Choisissez Créer > Créer un instrument et prenez un instrument (un synthé pour une basse ou des accords, la Drum machine pour la batterie). Il reçoit sa propre piste.
2. Dessinez un clip sur la piste : avec l'outil crayon, glissez sur les mesures voulues. Double-cliquez le clip pour l'ouvrir.
3. Ajoutez des notes avec l'outil crayon (ou cliquez les pas d'un motif de batterie), puis appuyez sur Espace pour écouter.
4. Activez la boucle, réglez le tempo en double-cliquant le nombre de BPM, et ajoutez d'autres pistes de la même façon.

## Charger des sons {#load-sounds}

Les instruments ont des préréglages. Faites un clic droit sur un appareil et choisissez Parcourir les patchs pour en charger un autre, ou ouvrez l'explorateur pour trouver des kits, des patchs et des échantillons. Glissez un fichier audio de votre ordinateur sur le morceau pour l'utiliser comme clip.

## Enregistrer {#record}

Branchez un clavier MIDI ou une entrée audio (Options > Configuration audio et MIDI... les choisit), armez la piste avec le bouton d'enregistrement de son en-tête, puis appuyez sur le bouton d'enregistrement du transport et jouez.

## Mixer {#mix}

Ouvrez le **Mixer** (F5). Glissez un fader pour régler le niveau d'un canal, et utilisez les boutons de panoramique, de sourdine et de solo. Pour ajouter un effet à une piste, appuyez sur Ctrl+E (Cmd+E sous macOS), tapez quelques lettres de son nom et appuyez sur Entrée.

## Sauvegarder et exporter {#save-and-export}

Ctrl+S (Cmd+S) enregistre le morceau. Fichier > Exporter > Exporter le morceau en fichier audio écrit un fichier audio du morceau, de son début jusqu'à la fin du dernier clip et de la queue des effets.

## Où trouver de l'aide {#where-to-get-help}

- **Le mode aide** (Maj+F1) : pointez une commande pour lire ce qu'elle fait.
- **La palette de commandes** (Ctrl+Maj+K, Cmd+Maj+K sous macOS) : tapez quelques lettres d'une commande et appuyez sur Entrée.
- **Édition > Historique d'annulation** liste chaque modification ; cliquez une ligne pour revenir au morceau tel qu'il était alors.
- Les [tutoriels pas à pas](https://atomikcircus.com/atomik-rack/tutorials/) montrent le reste, avec des images.

## La fenêtre principale {#the-main-window}

La fenêtre principale réunit la barre de transport, l'arrangement, le rack, la table de mixage et l'explorateur de
fichiers. Chaque partie explique ses commandes dans le mode aide, qui renvoie ici.

- **La barre de transport.** Lecture, Arrêt, Enregistrer, Boucle et le métronome, le tempo et la mesure, les repères
  de la plage de boucle, le tempo au tap et Q Rec (il cale sur une grille les notes que vous enregistrez). La barre
  garde ce qui tient dans sa largeur, le reste se trouve dans le menu à son extrémité droite. La petite lampe au coin
  de l'afficheur du tempo s'allume quand quelque chose tourne en arrière-plan (un rendu, une analyse, une recherche,
  une indexation ou un calcul de plugin) ; pointez-la pour voir quoi.
- **L'arrangement.** Une ligne par piste, avec les boutons Mute, Solo et Armer, les voies d'automation dessous et les
  clips dans le temps. Les outils du coin (Sélection, Crayon, Gomme, Rasoir, Enceinte, Mute, Loupe et Main) changent
  ce que font un clic et un glissé, et la grille d'aimantation à côté d'eux règle l'endroit où se posent les clips et
  les points. L'en-tête d'une piste audio a aussi un bouton TUNE, qui affiche l'accordeur de la piste comme le bouton
  TUNER de son panneau de rack. Un double-clic sur un en-tête de piste (hors de son nom et de ses boutons) sélectionne
  l'appareil de la piste et fait défiler le rack jusqu'à lui. Clic droit sur un en-tête puis Étirement à
  l'enregistrement donne aux nouveaux enregistrements d'une piste audio un type d'étirement (Beats, Tonal ou
  Rééchantillonnage) : le clip suit alors le tempo du morceau à partir du tempo où il a été enregistré. Désactivé, le
  choix par défaut, laisse les enregistrements tels quels.
- **Le piano roll.** S'ouvre sur un clip de notes. Il a les outils de sélection, crayon, gomme, rasoir et mute, une grille
  d'aimantation, la quantification, une gamme avec une tonique et un type sur lesquels les notes peuvent s'aimanter,
  des tampons d'accord, et les voies de contrôleurs sous la voie de vélocité.
- **Les onglets d'éditeur.** Tant qu'un éditeur occupe le panneau du bas, une rangée d'onglets en haut permet de passer
  de l'un à l'autre : Piano roll, Pas, Tab, Accords, Entraîneur, Sampler, Tranches et Audio. L'éditeur ouvert est allumé ;
  un clic sur un autre onglet l'ouvre sur la sélection courante (le piano roll, l'éditeur de tablature et l'éditeur de pas
  gardent le même clip de notes). Un onglet dont l'éditeur ne peut pas s'ouvrir est grisé, et son infobulle dit quoi
  sélectionner ou ajouter (une boîte à rythmes, un sampler, un découpeur de boucles, un clip audio, un clip de notes).
  **Échap** dans n'importe quel éditeur autre que le piano roll revient au piano roll, quand rien dans l'éditeur n'utilise
  la touche avant : un champ de texte, un glisser, une sélection ou un fret en cours de saisie prennent le premier Échap,
  le suivant revient. Dans le piano roll, Échap ferme le clip comme avant. Le menu Affichage > Éditeurs a **Retour au piano
  roll**, **Éditeur suivant** et **Éditeur précédent** (Ctrl+Tab et Ctrl+Maj+Tab ; Ctrl+Tab aussi sur macOS) pour parcourir
  les onglets qui peuvent s'ouvrir. Les fenêtres (Fretboard, Piano Keys, Vidéo) ne sont pas des onglets.
- **S'orienter dans un long morceau.** Affichage > Aperçu du morceau montre le morceau entier en miniature sous la
  règle de l'arrangement : un bloc par clip, la boucle et ses repères, la fin du morceau, les marqueurs et la tête de
  lecture, avec un cadre autour de ce que montre la ligne de temps. Faites glisser le cadre pour défiler, faites
  glisser l'un de ses bords pour zoomer (le bord opposé reste en place), ou cliquez n'importe où sur le bandeau pour
  amener cette partie du morceau au milieu de la vue (gardez le bouton enfoncé pour continuer à défiler). Une fine
  barre de défilement longe le bord droit des pistes, et les boutons moins et plus qui la suivent rendent toutes les
  pistes plus basses ou plus hautes ; le piano roll a les mêmes barre et boutons pour ses touches. Sur un pavé tactile
  qui envoie des gestes de pincement (celui d'un Mac), pincer zoome l'axe du temps autour du pointeur, comme Ctrl et la
  molette de la souris. Dans le piano roll, les notes des autres clips de la même piste apparaissent en filigrane
  derrière le clip ouvert, pour aligner une partie sur ce qui précède et ce qui suit : le bouton VOISINS de la barre de
  gamme (ou Clips voisins dans le menu des notes) les masque. Clip suivant (Page suivante) et Clip précédent (Page
  précédente) ouvrent dans le piano roll le clip de notes suivant ou précédent de la même voie. L'aperçu s'affiche ou
  se masque pour tous les morceaux, comme le bandeau des marqueurs. Le piano roll et l'éditeur de clip audio montrent
  le même bandeau sous leur barre d'outils, avec le clip ouvert en miniature (ses notes, ou sa forme d'onde et ses
  marqueurs de déformation) : le cadre marque ce que montre l'éditeur, et le faire glisser, faire glisser ses bords ou
  cliquer en dehors fonctionne comme dans l'arrangement.
- **Deux vues du morceau.** Affichage > Diviser l'arrangement partage l'arrangement en deux vues, l'une au-dessus de
  l'autre, avec un séparateur que l'on fait glisser pour donner plus de place à l'une. Chaque vue a son propre
  défilement et son propre zoom horizontaux et son propre défilement vertical : l'une peut montrer tout le morceau
  pendant que l'autre travaille de près sur une mesure. Les deux partagent le morceau : un clip sélectionné dans l'une
  l'est dans l'autre, la tête de lecture est la même, et une modification faite dans l'une ou l'autre est une étape
  du même historique d'annulation. La vue sous le pointeur reçoit les touches et les outils ; un glissement ou un menu
  ouvert garde sa vue jusqu'à sa fin. La liste des marqueurs et l'inspecteur restent avec la vue du haut. La division et
  le séparateur sont mémorisés d'une session à l'autre.
- **Plusieurs voies dans un même piano roll.** Quand une piste a deux voies de notes ou plus qui contiennent des clips,
  une pastille numérotée et colorée par voie apparaît après le bouton VOISINS. Les notes du clip ouvert sont au premier
  plan ; celles des clips des autres voies sont superposées derrière, dans la couleur de leur voie (celle réglée sur la
  voie, sinon une couleur tirée de son numéro). Cliquez sur une pastille pour masquer ou afficher les notes de cette
  voie (la voie du clip ouvert, entourée, reste toujours affichée). Avec l'outil de sélection, cliquez sur une note
  d'une autre voie pour ouvrir son clip et le modifier ; les autres outils dessinent par-dessus, comme sur la grille
  vide.
- **Mettre des notes en mute et dessiner des suites de notes.** Le piano roll a l'outil Mute (MUT dans la barre
  d'outils, touche Y) : cliquez sur une note pour la mettre ou la sortir du mute, ou sur une note d'une sélection pour
  inverser toute la sélection. Une note en mute reste dans le clip, est dessinée creuse et n'est pas jouée. Avec le
  crayon, maintenez Maj et faites glisser sur la grille pour peindre une suite de notes sur la rangée où vous avez
  appuyé, une par pas de grille franchi (revenir en arrière garde ce qui a été peint) ; glisser vers le haut ou le bas
  depuis le point d'appui change la vélocité des notes peintes ensuite. Un glissement simple du crayon dessine toujours
  une seule note plus longue.
- **Outils de notes sur des pistes entières.** Le menu de l'en-tête de piste propose Outils de notes sur la piste :
  quantifier (avec les derniers réglages du panneau de quantification), transposer d'un demi-ton ou d'une octave, rendre
  legato (avec un chevauchement ou un espace) et fixer ou mettre à l'échelle la vélocité, sur tous les clips de notes
  des pistes sélectionnées à la fois, en une seule étape d'annulation. Une transposition s'arrête quand la note la plus
  haute ou la plus basse atteint le bout du clavier, de sorte que les notes gardent leur forme.
- **Voies de paramètres dans un clip de notes.** Un clip de notes peut porter des voies de paramètres d'appareils (un
  balayage de filtre, un niveau d'envoi) qui jouent avec lui et qui se déplacent, se dupliquent, se coupent et bouclent
  avec lui ; la voie d'automation propre à la piste pour le même paramètre joue par-dessus. Transport > Enregistrer les
  paramètres dans les clips fait qu'une prise sur une piste de notes armée écrit les paramètres que vous bougez (un
  bouton, la fenêtre d'un plugin, un contrôleur assigné) dans le clip enregistré plutôt que dans la piste : Transport >
  Mode d'enregistrement des paramètres du clip choisit comment, comme pour les voies d'automation (Touch écrit tant que
  le contrôle est tenu et garde la valeur entre deux touches ; Écraser et Latch écrivent du premier mouvement d'un
  paramètre à la fin de la passe). Une prise de mouvements de boutons sans notes fait un clip sans notes. Dans le piano
  roll, la pastille PARAM de la zone sous la voie de vélocité montre les voies du clip ouvert sur l'axe du temps, à
  l'échelle propre du paramètre : cliquez pour ajouter un point, glissez pour dessiner à main levée, glissez un point
  pour le déplacer, clic droit ou gomme pour le supprimer, Ctrl-clic pour passer de la rampe au palier, ALLÉGER pour
  nettoyer la voie. Les flèches de la pastille de voie parcourent les voies du clip, et + VOIE ajoute une voie pour le
  dernier contrôle touché.
- **Quantifier les durées et les voies de paramètres.** Le panneau Quantifier a une ligne **Durée des notes** (Désactivé,
  ou une grille de la noire à la triple croche, un triolet ou une mesure) et une **Force de la durée** : chaque note
  quantifiée prend le multiple le plus proche de cette durée (au moins une grille), en partie sous 100 %, que son début
  soit quantifié ou non (une force de 0 pour le début ne change que les durées). **Déplacer les voies de paramètres**
  (activé par défaut, à côté de Déplacer les contrôleurs) emporte les points des voies de paramètres du clip avec les
  notes qui bougent : un point situé entre l'ancien début d'une note et le nouveau se déplace de la même distance, si
  bien qu'un balayage de filtre reste avec sa note. Le tout forme une seule étape d'annulation avec la quantification.
  Le menu Outils de notes du piano roll et des clips propose Quantifier la durée, qui cale les durées sur une noire, une
  croche, une double croche, une triple croche ou un triolet et laisse les débuts en place.
- **Groove d'un clip audio.** GROOVE D'UN CLIP AUDIO, dans le panneau Quantifier, mesure les transitoires du clip audio
  sélectionné (une boucle de batterie, une partie jouée) par rapport à la grille du morceau, avec le pas et le nombre de
  positions réglés au-dessus, et ajoute le résultat aux grooves du morceau sous le nom du clip. Il sert partout où un
  groove sert : Appliquer, le groove en direct d'un clip, d'une voie ou d'une piste. Un groove audio ne porte que le
  timing (toutes les échelles de vélocité valent 1) ; le clip n'est pas modifié et un clip inversé est refusé. Une seule
  étape d'annulation.
- **Contact d'automation dès l'appui.** Pendant qu'une prise enregistre, une voie en mode Touch écrit dès que vous
  appuyez sur son contrôle, et non à son premier changement : un bouton, un curseur ou un fader tenu sans bouger écrit la
  valeur qu'il affichait, et l'écriture s'arrête quand vous le lâchez. Il en va de même pour les contrôles propres à un
  plugin (du début à la fin de son geste), pour un contrôle MIDI assigné (de son premier message jusqu'à ce qu'il reste
  immobile une demi-seconde) et pour les faders sensibles au toucher d'une surface (du doigt posé au doigt levé). Latch
  démarre lui aussi à l'appui. La voie est tenue à la valeur affichée par le contrôle dès l'appui, pour ne pas lutter
  avec la main. Un clic droit n'appuie sur rien, et le bounce n'est pas touché.
- **Démarrer un pattern en cours de route.** Un clip de pattern (un clip de la voie Pattern d'un séquenceur pas à pas,
  d'un séquenceur CV ou d'un générateur de batterie) peut démarrer son pattern à un autre pas. Ouvrez Affichage >
  Inspecteur, sélectionnez le clip et réglez DÉCALAGE PATTERN (0 à 63 pas ; glissez ou faites défiler, ou double-cliquez pour
  saisir) : pendant que le clip joue, l'appareil démarre le pattern à ce pas, si bien qu'un clip qui commence sur une
  barre de mesure joue d'abord son quatrième pas avec un décalage de 3. Le décalage est enregistré avec le clip, se déplace, se
  copie et se coupe avec lui, et forme une seule étape d'annulation ; le paramètre Décalage de pas de l'appareil peut aussi être
  automatisé sur une voie à lui, qui l'emporte alors sur les clips. À 0 partout, un morceau joue et se bounce comme
  avant. Un projet qui utilise un décalage est au format de projet 49 et ne peut pas être ouvert par une version plus
  ancienne, qui dit quelle version il lui faut ; tout autre projet s'ouvre toujours dans une version 48.
- **Enregistrer sur plusieurs voies de notes.** L'en-tête d'une voie de notes après la première porte un point
  d'enregistrement : un anneau quand la voie n'est pas armée, plein quand elle l'est, et un clic dessus arme ou
  désarme la voie (Enregistrer sur la voie, dans le menu de l'en-tête de piste, fait de même pour la voie
  sélectionnée, y compris la voie 0). Une prise est écrite sur chaque voie armée de la piste. Avec exactement deux
  voies armées, Répartition des voies, dans le menu de l'en-tête de piste, envoie chaque note à l'une des deux : Pas de
  répartition, Répartir par touche (les notes sous le point de répartition vont à la voie du bas, les autres à celle
  du haut) ou Répartir par vélocité, avec Abaisser et Relever le point de répartition pour le déplacer (d'un demi-ton,
  ou de 8 pour une vélocité) ; les deux en-têtes montrent ce que prend chaque voie (`<60` et `>=60`). La règle
  appartient à la piste : elle est enregistrée avec le morceau, revient à son ouverture et forme une seule étape
  d'annulation. Réglages > Workflow > Enregistrement sur des
  clips propose un troisième choix, Voies alt : un enregistrement en boucle écrit chaque passe sur une nouvelle voie de
  notes à elle, les voies des passes précédentes coupées et la dernière passe jouant, en une seule étape d'annulation
  (un enregistrement d'une seule passe est écrit comme en Remplacer, et une piste sans la place d'une voie par passe
  garde ses passes comme prises). Groove de la voie et Retirer le groove de la voie (menu de l'en-tête de piste)
  donnent à la voie sélectionnée le groove choisi dans le panneau Quantifier, à sa force, ou la rendent à celui de la
  piste, en une seule étape d'annulation. Le groove est un réglage de la voie, enregistré avec elle : chaque clip de la
  voie le joue, les clips ajoutés plus tard aussi, et les notes ne changent pas. Le groove le plus précis joue : celui
  d'un clip (panneau Quantifier, sur un clip) l'emporte sur celui de la voie, et celui de la voie sur celui de la piste ;
  ils ne s'additionnent jamais.
- **Voies audio empilées, Dub et Alt sur les pistes audio.** Une piste audio peut avoir plusieurs voies, comme une piste
  de notes : Ajouter une voie de notes, Renommer la voie de notes, Supprimer la voie de notes, Couper la voie, Solo de
  la voie, Enregistrer sur la voie et Couleur de la voie, dans le menu de l'en-tête de piste, marchent sur elles (sur
  une piste audio, la voie ajoutée est une voie audio), et chaque voie après la première a un en-tête avec son
  nom, M, S et un point d'enregistrement. Les voies jouent ensemble (leur son est additionné dans le canal de la piste
  avant sa tranche) et les prises et le montage de prises marchent toujours à l'intérieur de chaque voie. Dub et Alt
  (Pavé num. 3 et 6) marchent sur les pistes audio armées comme sur les pistes de notes : Dub ajoute une voie et la
  passe suivante y est enregistrée pendant que les voies plus anciennes continuent de jouer, et Alt fait de même et coupe
  la voie de la dernière passe, si bien que la nouvelle passe la remplace. Une prise est écrite sur la voie choisie au
  moment où elle commence : une passe encore en cours d'écriture quand vous appuyez sur Dub arrive donc sur la voie où
  elle a commencé ; une prise audio va sur une seule voie, la première voie armée. Les fichiers audio déposés ou importés sur une piste audio existante, et l'audio collé, arrivent sur sa voie sélectionnée. Chacun forme une seule étape
  d'annulation avec l'enregistrement. Un projet qui a une répartition de voies enregistrée, un groove de voie ou
  plusieurs voies audio (ou un nom, un muet, un solo ou une couleur sur une voie audio) est au format de projet 51 et ne
  peut pas être ouvert par une version plus ancienne, qui dit quelle version il lui faut ; tout autre projet s'ouvre
  toujours dans une version 50.
- **Un décalage de temps pour chaque entrée MIDI.** Réglages > Audio > Décalages de temps des entrées MIDI liste les
  entrées de clavier activées, chacune avec un décalage en millisecondes ; un clic le fait passer par -50, -20, -10, -5,
  0, +5, +10, +20 et +50 (une valeur écrite dans `settings.json`, jusqu'à 200 de chaque côté, est conservée). Un décalage
  positif place plus tard tout ce que le port envoie, un décalage négatif plus tôt, pour compenser un contrôleur lent
  ou rapide : il déplace ce que le port joue et ce qu'une prise enregistre. Chaque port a son propre décalage, et un
  port est rouvert quand son décalage change.
- **Le bandeau d'expression.** Une note peut porter ses propres courbes de hauteur, de pression et de timbre (les
  trois dimensions du MPE, enregistrées depuis un clavier MPE ou dessinées ici). Sélectionnez une note qui a des
  courbes, ou lancez Éditer l'expression des notes depuis la palette de commandes pour n'importe quelle note (cela
  marche aussi avec plusieurs notes sélectionnées), et un bandeau s'ouvre à côté, avec un onglet pour chaque courbe.
  Cliquez dans l'espace vide pour ajouter un point et faites glisser un point pour le déplacer (Maj le déplace
  finement, Ctrl cale une hauteur sur le demi-ton) ; Alt-clic ou double-clic sur un point le supprime ; faites
  glisser depuis l'espace vide pour sélectionner plusieurs points et les déplacer ou les supprimer ensemble ; avec
  l'outil Crayon, un glissé dessine la courbe à main levée. Le bouton d'échelle de hauteur passe successivement par
  48, 24, 12 et 2 demi-tons de chaque côté. Appliquer copie la courbe de la première note sélectionnée vers les
  autres notes sélectionnées, étirée à la longueur de chacune. Chaque geste est une étape d'annulation. Les courbes
  sortent en MPE : réglez l'appareil de sortie MIDI sur une zone basse ou haute, ou appuyez sur MPE dans le panneau
  d'un plugin qui ne prend que du MIDI ordinaire ; les plugins qui acceptent les expressions de notes reçoivent les
  courbes sans cela.
- **La table de mixage.** Une tranche par canal, avec ses sections (entrée, égaliseur, compresseur, envois, pan et
  fader), les emplacements d'insert, le choix de la sortie, des instantanés de tout le mixage (jusqu'à 256) et des
  groupes qui déplacent plusieurs faders ensemble. Un groupe peut se placer dans un autre groupe (Placer dans le groupe
  dans le menu de la plaque d'un groupe, ou Table de mixage > Placer le groupe dans un groupe) : le niveau, la sourdine et le
  solo du groupe extérieur valent pour tout ce qu'il contient, un groupe qui joue dans un bus envoie ce bus dans le bus
  du groupe au-dessus, et la table de mixage affiche les groupes d'un groupe juste après lui, décalés d'une barre par
  niveau, avec une flèche pour les replier ou les montrer. Les groupes vont jusqu'à huit niveaux de profondeur ; un
  groupe qui a une voie d'automation ne peut pas être imbriqué.
  **Trier la sélection** (Mixer > Trier la sélection, le menu contextuel d'une tranche et celui d'un appareil du
  rack, avec deux canaux ou plus sélectionnés) range les canaux sélectionnés par nom (« Synth 2 » avant « Synth 10 »,
  sans tenir compte de la casse), par type (instruments, boîtes à rythmes, pistes audio, retours d'effet, le reste, puis
  par nom) ou par ordre des pistes, et fait de même pour leurs appareils dans le rack et leurs pistes dans
  l'arrangement, en une seule étape d'annulation. Les canaux sélectionnés échangent leurs places parmi celles qu'ils
  occupent : les autres ne bougent pas, un appareil garde sa colonne du rack et une piste reste dans son dossier. Un
  canal dont la piste est gelée reste où il est. Un tri qui ne change rien est refusé.
- **L'explorateur de fichiers.** Les emplacements à gauche, les fichiers à droite. Il trie par nom, durée ou taille,
  écoute un aperçu de l'audio quand vous sélectionnez un fichier, et avance et recule comme un navigateur web. Tous les
  emplacements liste d'un coup les fichiers du dossier de la bibliothèque et de chaque dossier en signet, d'après un
  index tenu à jour en arrière-plan (un disque absent garde ses fichiers listés) : une seule recherche trouve un
  fichier où qu'il soit. Espace sur une rangée `.mid` joue ses notes. Dans la section Appareils, le menu du clic droit
  propose Masquer l'appareil et Afficher les appareils masqués pour garder la palette aux appareils que vous utilisez.
  Une étoile ou un tag sur un appareil intégré agit comme sur un fichier : les lieux Favoris et de tags le listent, et
  une étoile le place aussi en tête de son groupe dans le navigateur d'appareils du rack.
  Les plugins installés y figurent aussi, à côté des appareils intégrés, avec les mêmes Masquer l'appareil, Favori et
  Tags (l'étoile et les tags sont ceux du Gestionnaire de plugins, gardés par identifiant de plugin :
  une nouvelle analyse les conserve) ; les lieux Favoris et de tags les listent aussi, et un double clic ajoute le
  plugin au rack. Gestionnaire de plugins > Désactiver reste un interrupteur à part. Réglages > Workflow > Placement
  au dépôt choisit si l'audio déposé commence à la position de dépôt, à la tête de lecture ou au début du morceau.
  Réglages > Workflow > Mode de warp à l'import choisit le mode d'étirement d'un clip warpé à l'import (Temps, Tonal
  ou Rééchantillonnage), et Détecter le tempo à l'import coupe la lecture du tempo du fichier (ses métadonnées, ou la
  longueur de ses mesures) : désactivé, seul Warp à l'import > Tous les fichiers warpe, au tempo du morceau. Réglages > Workflow > Destination de l'import choisit où Fichier > Importer de l'audio
  place les fichiers (la piste audio sélectionnée et sa voie sélectionnée, de nouvelles pistes, ou la piste sélectionnée
  s'il y en a une, par défaut) et Position de l'import les fait commencer à la tête de lecture (par défaut) ou au début
  du morceau.
- **Numérotation du do central.** Réglages > Workflow > Le do central (note 60) est choisit C4 (par défaut) ou C3 pour
  le numéro d'octave de chaque nom de note : touches et règle du piano roll, inspecteur de notes, éditeurs de zones et
  d'échantillons, accordeur, clavier piano, entrées Hauteur des outils de notes et noms du mappage MIDI. Les noms de
  notes tapés dans l'inspecteur sont lus de la même façon. Ce choix est une préférence d'affichage gardée dans
  `workflow.json` ; les morceaux ne changent pas.
- **Décaler d'un tick.** Dans le séquenceur et le piano roll, `Alt+,` et `Alt+.` (`Opt` sur macOS) décalent d'un tick vers
  la gauche et vers la droite les clips ou les notes sélectionnés, comme le faisaient déjà `Ctrl+Alt+Maj+Gauche` et
  `Droite` (`Cmd+Opt+Maj` sur macOS). Les touches historiques ne changent pas.
- **Historique d'annulation.** La première fois dans une session que l'historique d'annulation abandonne ses plus
  anciennes étapes (au-delà de 1 000 étapes ou de son budget de mémoire), la ligne d'état le dit : « Les plus anciennes
  étapes d'annulation ont été abandonnées pour économiser la mémoire » ; elle ne le dit qu'une fois.
- **Le rack.** Chaque appareil a un nom, un bouton de repli et ses propres commandes. Survolez un bouton en mode aide
  pour lire sa plage et ce que fait son appareil.
- **Copier des clips vers une autre piste.** Sélectionnez un clip, copiez-le (Ctrl+C ou Copier du clic droit),
  sélectionnez une autre piste (son en-tête) ou cliquez sur une voie de celle-ci, puis collez (Ctrl+V) : le clip arrive
  sur cette piste au moment d'où il a été copié. Cliquez sur un endroit d'une voie avant de coller, ou déplacez la tête
  de lecture après la copie, et il arrive là à la place. Coller encore met la copie suivante juste après la dernière.
  Sur la piste d'où vient le clip, le collage va à la tête de lecture, qui passe ensuite à la fin de la copie : les
  collages répétés se suivent. Les clips de notes se collent sur les pistes d'instrument et les clips audio sur les
  pistes audio ; dans l'autre sens, la ligne d'état le dit et rien ne change. Plusieurs clips de plusieurs pistes collés
  sur une piste vont chacun sur une voie de leur sorte et gardent leurs écarts dans le temps. Une seule étape
  d'annulation à chaque fois.

## Le mode aide {#help-mode}

Aide > Mode aide, ou Maj+F1, l'active et le désactive (F1 seul ouvre la liste des raccourcis clavier). Tant qu'il est
actif, un panneau d'aide se place au-dessus de la ligne d'état et le morceau lui cède la place. Pointez une commande
et le panneau affiche :

- **Le titre et le texte.** Le nom de la commande et une à quatre phrases à son sujet. Un bouton, un interrupteur ou un
  choix d'appareil affiche son nom, sa plage et son unité, et une ligne sur l'appareil auquel il appartient.
- **Le raccourci.** La touche de la commande que lance la commande pointée, lue dans votre clavier, de sorte qu'une
  touche réassignée s'affiche.
- **Plus.** Un lien vers la section de cette documentation qui en parle ; cliquez dessus pour ouvrir la section dans
  le manuel intégré (voir [Manuel](#manual)). Rien n'est envoyé nulle part.

Rien n'est bloqué : les clics, les glissés et les touches fonctionnent comme d'habitude, et les info-bulles ordinaires
restent désactivées tant que le mode est actif. Le panneau garde la dernière commande qu'il a expliquée tant que le
pointeur est sur un espace vide ou sur le panneau lui-même, afin que le lien reste accessible. Une commande qui n'a
pas encore de texte d'aide affiche à la place le texte de son info-bulle. Le mode n'est pas enregistré ; chaque
session démarre avec lui désactivé.

## Le manuel {#manual}

Aide > Manuel (Ctrl+F1, ou Cmd+Alt+F1 sur macOS) ouvre cette documentation dans l'application. Il fonctionne hors
connexion : le texte est le même fichier que celui de la documentation de la page du projet, compilé dans le
programme, si bien que les deux ne diffèrent jamais. La palette de commandes liste chaque section sous la forme
« Manuel : <titre> », et le lien Plus du mode aide ouvre le manuel à sa section. Quand l'interface est en français, le
manuel s'ouvre en français ; le sélecteur « English / Français » en haut du manuel permet de lire l'autre langue.

- **La table des matières.** À gauche, construite à partir des titres des documents : celui-ci, puis la référence du
  clavier. Cliquez sur une ligne pour y aller ; la molette fait défiler la liste.
- **La page.** À droite : titres, paragraphes, texte en gras et en italique, code, listes, tableaux et liens entre
  sections, dessinés aux couleurs du thème. Une image est montrée sous la forme de sa description. Haut et Bas, Page
  préc. et Page suiv., Début et Fin, la molette et la barre de défilement permettent de parcourir la page.
- **La recherche.** Tapez dans le champ du haut : chaque mot doit figurer dans un titre, ou dans un paragraphe, un
  élément de liste, un tableau ou un bloc de code d'une section. Les résultats sont classés : un titre égal à ce que
  vous avez tapé vient en premier, puis les titres qui commencent par ces mots, puis les autres titres, puis les
  sections où les mots reviennent le plus. Chaque résultat montre une ligne autour de la correspondance, avec les
  mots trouvés en gras. Haut et Bas choisissent un résultat, Entrée ou un clic l'ouvre, et Échap efface la recherche
  (un second Échap ferme le manuel). La recherche porte sur la langue affichée.
- **Précédent et Suivant.** Les deux boutons à gauche du champ de recherche, ou Alt+Gauche et Alt+Droite, parcourent
  les endroits où vous êtes passé, comme dans un navigateur web. Un lien, une ligne de la table des matières et un
  résultat ajoutent chacun un endroit.
- **Les liens.** Un lien vers une section du manuel y mène. Un lien vers une page que le manuel ne contient pas (la
  référence des appareils, les autres documents du projet) ouvre cette page dans le navigateur, par la même requête
  unique vers une adresse fixe que celle d'Aide > Documentation. Aide > Documentation ouvre toujours la page du
  projet. Ces documents ne sont écrits qu'en anglais.

Échap, un clic en dehors du panneau, ou de nouveau Ctrl+F1 ferme le manuel.

## Les appareils {#devices}

Chaque appareil intégré a une face avant dans le rack, et le navigateur d'appareils les liste par genre : instruments,
effets, players et mixeurs. Le mode aide explique les boutons, interrupteurs et choix d'un appareil : pointez-en un
pour lire sa plage, son unité et une ligne sur l'appareil auquel il appartient. Les plugins aux formats VST3 et CLAP
se placent dans le rack de la même façon (voir [Plugins](#plugins)).

La référence de chaque appareil intégré est [DEVICES.md](../DEVICES.md) : ses prises, ses paramètres, ses plages, son
comportement et ses limites. Elle est longue, le manuel renvoie donc vers elle sur la page du projet au lieu d'en
contenir une copie.

**Habillages.** Chaque instrument et chaque effet intégré a trois habillages, des faces avant facultatives dessinées pour
lui. Un habillage ne change que l'apparence : les commandes restent à leur place et le son est le même. Faites un clic
droit sur l'appareil et choisissez **Habillage** ; avec plusieurs appareils sélectionnés, le choix s'applique à tous ceux
qui ont cet habillage, en une seule étape d'annulation. L'habillage est enregistré avec le morceau, et un patch
enregistré ne le contient pas. L'habillage choisi est retenu : le prochain appareil du même type le reçoit, dans ce
morceau et dans les nouveaux (choisissez Standard pour revenir en arrière). Pour les appareils dont vous n'avez jamais
choisi l'habillage, Réglages > Interface > **Habillage des nouveaux appareils** en choisit un parmi ceux que plusieurs
appareils ont en commun. Les morceaux que vous chargez gardent les leurs.

### Six-Op FM et le synthé à tables d'ondes {#six-op-fm-and-the-wavetable-synth}

**Six-Op FM** est un instrument à six opérateurs. Chaque opérateur est une onde sinusoïdale dont la hauteur est un
rapport de la touche jouée (ou une fréquence fixe) et dont la sortie peut déformer la phase d'un autre opérateur,
ce qui donne les cloches, pianos électriques et basses de la modulation de fréquence. Le choix Algorithme sélectionne
l'une des douze façons de relier les opérateurs, et Retour laisse l'opérateur 6 se moduler lui-même. Chaque
opérateur a son niveau, sa sensibilité à la vélocité, son échelle de touche (plus faible d'un côté du do central) et
son échelle de vitesse (enveloppes plus rapides sur les touches aiguës), et une enveloppe à quatre étages faite de
quatre niveaux et quatre temps : une note part du niveau 4, monte au niveau 1, passe aux niveaux 2 et 3 et s'y
maintient tant que la touche est enfoncée, et le relâchement va au niveau 4. C'est plus qu'une attaque, un déclin, un
maintien et un relâchement : un son peut gonfler, se creuser et remonter. L'appareil joue jusqu'à 16 voix (ou une
seule, avec glissando), a une enveloppe de hauteur, un LFO et une molette qui ouvre l'indice de modulation, et part
d'un patch initial à deux opérateurs. Le Synthé FM à quatre opérateurs reste dans le navigateur tel qu'il était.

Le panneau de Six-Op FM dessine le routage. Le schéma montre les six opérateurs sous forme de boîtes reliées par des
lignes, avec une barre sous chacun de ceux qui atteignent la sortie. Cliquez sur un opérateur pour l'activer ou le
couper, et cliquez sur les flèches, sur l'espace libre autour des boîtes ou tournez la molette pour parcourir les douze
routages. Chaque opérateur a sa propre rangée : ses interrupteurs Activé et Fixe, le ratio, le réglage fin, le
désaccord, le niveau, la vélocité, les échelles de touche et de vitesse, et un dessin de son enveloppe. Faites glisser
un point du dessin vers le haut ou le bas pour son niveau, vers la gauche ou la droite pour son temps (un glissement
entier est une seule action annulable), et double-cliquez dessus pour le remettre ; Échap pendant un glissement
remet les valeurs. Les mêmes valeurs d'enveloppe sont des boutons sur la face arrière, avec le choix de l'algorithme,
les réglages des voix et les trims CV.

Le **synthé à tables d'ondes** reçoit trois ajouts, tous inactifs par défaut pour que les patchs existants sonnent
pareil. Chaque oscillateur peut **morpher entre deux tables** : choisissez une seconde table (Table B) et tournez
Morphing de 0 (la première table) à 1 (la seconde) ; l'enveloppe de mod et le LFO peuvent le balayer, et la Position
parcourt toujours les images des deux tables. Une table déposée ou dessinée peut avoir **16, 32 ou 64 images** (le
choix Images de la table), si bien qu'un long échantillon ou un long balayage dessiné garde plus de détails. Et
l'éditeur de table a des **pinceaux** : le bouton Pinceau passe du crayon à un pinceau de lissage, un pinceau
harmonique qui dessine une courbe arrondie et un pinceau de bruit qui rend l'image rugueuse près du trait. Avec plus
de 16 images, la liste de l'éditeur défile à la molette.

### Le Graintable {#the-graintable}

Le **Graintable** est un instrument à deux moteurs sonores dans chaque voix, la case A et la case B, avec un bouton
Mélange qui fait un fondu entre elles (à 0 on entend A, à 1 on entend B, au milieu les deux). Chaque case choisit un
moteur. **Grains** joue un son comme un nuage de petits grains : déplacez la Position dans le son, réglez la Taille et
la Densité des grains, ajoutez de la Dispersion pour un éparpillement au hasard ou un Balayage pour dériver dans le
son, inversez une partie des grains. **Table d'ondes** joue l'une des douze tables du synthé à tables d'ondes à la
hauteur de la touche, la Position de la case parcourant la table. **Spectral** joue le spectre du son image par
image : tenu à une position, c'est un son stable et cristallin ; le Décalage spectral ajoute des hertz à chaque
partiel, ce qui le rend métallique et inharmonique, et le Flou spectral étale les partiels en une nappe. **Pitch
sync** sert à une voix ou à un instrument qui doit garder sa hauteur pendant que l'on balaie le son : il trouve la
hauteur du son, lance un petit grain à chaque période de la hauteur jouée et laisse la voyelle où elle était ; la
Plage de hauteur dit quel genre de voix chercher.

Grains, Spectral et Pitch sync lisent une **source**, choisie par case : l'échantillon, ou l'audio branché sur les
entrées de l'appareil (Direct). Un nouvel appareil part d'une nappe vocale intégrée comme échantillon et sonne donc
tout de suite ; déposez un fichier sur l'appareil, ou chargez-en un depuis le navigateur, pour la remplacer (il est
enregistré dans le projet comme celui du Sampler granulaire). L'appareil garde les dernières secondes de son entrée,
la Longueur du direct dit combien en lisent les moteurs, et **Gel** arrête l'enregistrement : les notes continuent
alors de jouer le son de cet instant, quoi que devienne l'entrée. Chaque case a sa Transposition et son Pan, et les
deux cases peuvent jouer le même moteur avec des réglages différents. Un filtre, deux enveloppes, deux LFO, une matrice
de modulation à huit emplacements, la molette de modulation (qui ouvre la dispersion), l'expression par note et
jusqu'à 16 voix complètent l'ensemble.

Le Graintable a un panneau à lui. La case A et la case B sont deux colonnes (le moteur, la source et le choix de table,
puis la position, la transposition et le pan), avec le Mélange et le Niveau entre elles et l'entrée directe à droite :
un gros bouton GEL qui s'allume tant que l'entrée est figée, et la Longueur du direct. En dessous viennent les vues de position (plus bas), la section
des grains, la plage du Pitch sync, le filtre, les sections de hauteur et de spectre, les deux enveloppes dessinées et
les deux LFO. Une commande qu'aucun moteur n'utilise est assombrie (la section des grains tant qu'aucune case ne joue
de grains, le choix de table d'une case qui n'est pas une table d'ondes, etc.) ; une commande assombrie fonctionne
quand même, elle n'est simplement pas entendue. Dans le dessin d'une enveloppe, faites glisser le point A, D ou R vers
la gauche ou la droite pour le temps d'attaque, de decay ou de relâchement ; le point D règle aussi le sustain quand on
le déplace vers le haut ou le bas. Un glissement entier est une seule étape d'annulation, Échap remet les valeurs, et
un double clic sur un point le remet à zéro. Les boutons d'enveloppe, les voix, la plage de pitch bend, la dispersion
de la molette et les réglages CV sont sur la face arrière, à côté des prises.

Sous les deux cases se trouvent leurs vues de position, VUE A et VUE B, côte à côte. Une vue montre ce que lit sa case
et à quel endroit : pour un moteur grains, spectral ou Pitch sync qui lit l'échantillon, la forme d'onde de
l'échantillon chargé (le son intégré s'il n'y en a pas) ; s'il lit l'entrée directe, les crêtes des dernières secondes
entendues, les plus anciennes à gauche et les plus récentes à droite, sur la Longueur du direct ; pour le moteur à
table d'ondes, les trames de sa table côte à côte, les deux entre lesquelles se trouve la position allumées. La ligne
est la position, la bande teintée autour d'elle la dispersion (aussi large que le dit le bouton Dispersion) et, pour
le moteur à grains, une barre sous la position aussi longue qu'un grain par rapport à la fenêtre, la taille du grain
étant écrite en haut. Cliquez ou faites glisser dans une vue pour régler la position de sa case : un glissement entier
est une seule étape d'annulation et Échap remet la position. Les repères suivent les boutons ; une modulation déplace
le son, pas le dessin. Une case dont le moteur est coupé assombrit sa vue. Les crêtes de l'entrée directe ne sont
relevées que tant qu'une vue qui les montre est à l'écran.

### Modèle physique {#physical-model}

Le **Modèle physique** est un instrument fait de deux parties, un **résonateur** et un **excitateur**, qu'une touche
réunit. Le résonateur est ce qui résonne, et la touche l'accorde : une **Corde** (un guide d'onde, avec un Déclin, une
Brillance et une Raideur qui fait filer les partiels aigus vers le haut), une **Lame frappée** (douze modes, avec un
Accord de lame libre, de lame de marimba, de cloche ou la série harmonique, et un Matériau qui va du bois, dont les
partiels aigus s'éteignent aussitôt, au métal, qui sonne longtemps) ou un **Tuyau** (un tuyau à Anche, fermé à un bout,
ou une Flûte, ouverte aux deux bouts). L'excitateur est ce qui le met en branle : un **Pincement** ou une **Frappe**
(un maillet ; la Position dit où il tombe et la Dureté à quel point il est sec), un **Archet** (le frottement entre
l'archet et la corde, avec une Pression de l'archet et une Vitesse de l'archet), un **Souffle** (sur un tuyau l'anche ou
le biseau, avec une Pression du souffle, du bruit et une raideur ; sur une corde ou une lame un bruit avec lequel elle
résonne) ou l'**Entrée**, le son que vous branchez sur les entrées audio de l'appareil, qui fait résonner le
résonateur de chaque touche tenue.

Un archet, un souffle et l'entrée continuent de sonner tant que la touche est tenue, en montant sur l'Attaque, et la
pression de la touche (une pression de canal, une pression de touche ou la pression d'une note) s'ajoute à la
pression de l'archet et à celle du souffle : un gonflement sur une touche est donc un crescendo. Quand on lâche, le
**Relâchement** est l'étouffoir : le son retombe en au plus ce temps, et un long Relâchement le laisse résonner. Un
Corps (les corps des Cordes pincées) colore la somme, jusqu'à 16 Voix jouent à la fois, la plus ancienne étant reprise
quand il n'y en a plus, l'accord d'une note courbe sa hauteur et son glissement déplace la frappe. Le résonateur et
l'excitateur sont lus au début d'une note : on peut donc les changer entre deux notes. L'appareil a son propre panneau,
avec une section pour ce dont chaque partie a besoin.

### Correction de hauteur {#pitch-correction}

**Correction de hauteur** accorde une voix ou un instrument monophonique pendant qu'il joue. Elle écoute la hauteur de
son entrée, trouve la note la plus proche d'une gamme et amène le son dessus, en gardant la voyelle (les formants) où
elle était pour que la voix ne devienne pas un dessin animé. Choisissez la gamme et la fondamentale sur l'appareil, ou
prenez-la dans le morceau : la Source de la gamme propose la tonalité du morceau, les notes de l'accord qui joue à cet
instant, ou l'une des gammes nommées du morceau. Les notes envoyées à son entrée de notes prennent le dessus : tenez
une note et la voix est tirée vers elle (dans l'octave la plus proche), tenez un accord et la voix choisit parmi ses
notes ; relâchez et la gamme s'applique de nouveau. La Vitesse de correction est la rapidité avec laquelle la
correction arrive (à gauche, l'effet dur et instantané, à droite la hauteur glisse dans chaque note), la Quantité
dose toute la correction, et l'Humanisation garde le mouvement naturel de la voix : à 0 la hauteur est aplatie sur la
note, à 1 seul le centre de chaque note est déplacé et le vibrato reste. Les Formants à leur valeur maximale gardent
la voyelle ; en les baissant, la voyelle suit la hauteur. La Plage dit ce que vous accordez (voix graves et basses, la
plupart des voix, ou voix aiguës et instruments) : plus la plage est basse, plus l'appareil doit voir de son avant
d'agir, donc plus la latence grandit, et l'appareil la signale au morceau pour que tout reste en place. Les souffles,
les consonnes et le silence passent sans changement.

Le **Transpositeur** a deux qualités de plus, Voix et Studio, qui gardent la voyelle d'une voix où elle était pendant
que la hauteur bouge, ce qui évite qu'une voix transposée devienne un chipmunk ou un géant. Garder les formants (actif
par défaut) maintient la voyelle en place, et le Décalage des formants la déplace à part, vers le haut ou le bas,
avec ou sans changement de hauteur. Voix convient à une voix ou un instrument seul et a les mêmes plages, et la même
latence, que la Correction de hauteur ; Studio travaille sur tout, un accord ou un mix entier compris, et a toujours
une latence d'une trame, environ 43 ms. Les deux signalent leur latence au morceau. Rapide, Équilibrée et Lisse
fonctionnent comme avant et ignorent ces commandes.

Le **Vocodeur** a un second moteur à côté de ses bandes. Le Mode choisit entre Bandes (le vocodeur à canaux classique,
inchangé et par défaut) et Spectral, qui travaille sur le spectre lui-même : le spectre de la porteuse est modelé par
l'enveloppe spectrale du modulateur, le contour de son spectre qui porte la voyelle d'une voix. La Résolution décide de
la part de ce contour qui est gardée (basse pour des formes larges proches de voyelles, haute pour suivre le moindre
détail), et le Décalage des formants le déplace vers le haut ou le bas, jusqu'à une octave de chaque côté, sans changer
la hauteur de la porteuse. L'Attaque et le Relâchement lissent l'enveloppe d'un instant à l'autre ; les réglages des
bandes et le Souffle ne font rien dans ce mode. Le mode spectral retarde le son d'une trame, environ 21 ms, et le
signale au morceau pour que tout reste en place (la partie sèche du Mix est retardée de la même durée). Le mode Bandes
n'a pas de latence, et un patch d'avant sonne comme avant.

## Le lanceur {#launcher}

Le lanceur est une seconde façon de faire de la musique à côté de l'arrangement : une grille de clips en boucle que
vous démarrez et arrêtez en direct, et qui peuvent être écrits dans l'arrangement. Affichage > Lanceur (F10) l'affiche
à la place du rack, l'arrangement restant en dessous ; la même commande le masque à nouveau. Tant que le rack n'est pas
dans la fenêtre principale, le lanceur prend à sa place le panneau du bas.

- **La grille.** Chaque piste de notes ou audio est une colonne, dans l'ordre et les couleurs de la liste des pistes de
  l'arrangement ; chaque ligne est une scène. Un emplacement contient un clip : son nom, une petite image de ses notes
  ou de sa forme d'onde et un triangle de lecture. La colonne des scènes, à droite, a un bouton de lancement et le nom
  de la scène (double-clic pour la renommer) ; la rangée sous la grille a un carré d'arrêt pour chaque piste et TOUT
  ARRÊTER. Un emplacement qui joue a une barre le long de son bord inférieur qui suit la boucle, et un emplacement qui
  attend son moment est cerclé et clignote. Les emplacements appartiennent aux pistes de notes et aux pistes audio.
- **Faire des clips.** Double-cliquez sur un emplacement vide pour créer un clip de notes d'une mesure et l'ouvrir dans
  le piano roll ; double-cliquez sur un clip pour l'ouvrir. Faites glisser un emplacement vers un autre pour le
  déplacer, avec Ctrl (Cmd sur macOS) enfoncé pour le copier. Le menu du clic droit d'un emplacement le renomme, le
  colore, règle la longueur de sa boucle (1 à 32 mesures), règle sa quantification du lancement et le duplique ou le
  supprime ; celui d'une scène insère, duplique et supprime des scènes. Édition > Copier, Couper, Coller, Dupliquer et
  Supprimer agissent sur l'emplacement sous le curseur. Affichage > Lanceur > Clip vers le lanceur place le clip
  d'arrangement sélectionné dans l'emplacement de sa piste à la ligne du curseur, et Clip du lanceur vers
  l'arrangement place le clip sous le curseur à la tête de lecture.
- **Lancer.** Cliquez sur le triangle d'un emplacement, ou déplacez le curseur avec les flèches et appuyez sur
  Entrée ; Maj+Entrée, ou le triangle de la colonne des scènes, lance toute la scène. Un lancement attend la
  prochaine limite de la quantification du lancement (le bouton à droite de la barre du haut la fait défiler ;
  Affichage > Lanceur > Quantification du lancement la liste ; Aucune, 1/16, 1/8, 1/4, 1/2, 1 mesure, 2 mesures ou
  4 mesures, 1 mesure par défaut ; un emplacement peut avoir la sienne) et les limites sont exactes à travers les
  changements de tempo et de mesure. Le clip joue ensuite depuis son propre début et boucle. Si le transport est à
  l'arrêt, le lancement le démarre là où il se trouve ; une position sur une barre de mesure lance aussitôt.
- **Lancer par-dessus l'arrangement.** Tant qu'une piste joue un emplacement, ses clips d'arrangement sont muets. La
  piste rejoue son arrangement quand son emplacement s'arrête (le carré d'arrêt sous la piste, ou Arrêter tous les
  clips : les deux attendent la quantification du lancement) ou aussitôt avec RETOUR À L'ARRANGEMENT, qui est allumé
  tant qu'une piste joue un emplacement. Avec La scène arrête les pistes vides activé (par défaut), le lancement d'une
  scène arrête aussi les pistes qui jouent un emplacement et n'en ont aucun dans cette ligne. Les notes qui sont
  actives quand un emplacement s'arrête ou qu'un autre démarre sont relâchées.
- **Enregistrer les lancements.** Activez ENREGISTRER LES LANCEMENTS (ou Affichage > Lanceur > Enregistrer les
  lancements), puis appuyez sur Enregistrer. Tout ce que vous lancez à partir de là est écrit dans l'arrangement à
  l'arrêt : chaque lancement devient un clip des notes de l'emplacement à la position du morceau où il a réellement
  commencé, aussi longtemps qu'il a joué, en boucle quand il a duré plus que l'emplacement. L'ensemble de la passe est
  une seule étape d'annulation. Aucune piste n'a besoin d'être armée ; avec des pistes armées, les notes que vous
  jouez sont enregistrées comme d'habitude à côté. Appuyez ensuite sur RETOUR À L'ARRANGEMENT pour écouter
  l'enregistrement.
- **Audio et glissés.** Un emplacement audio contient un clip audio (son fichier, son gain et ses fondus) et le joue
  sans warp, en boucle sur la longueur de l'emplacement. Déposez un fichier audio sur un emplacement audio, ou un
  fichier MIDI sur un emplacement de notes, pour en faire son clip ; faites glisser un clip d'arrangement sur un
  emplacement pour l'y copier, et un emplacement sur une voie d'arrangement pour y écrire un clip.
- **Pas encore fait.** L'audio warpé dans les emplacements, le lancement depuis un contrôleur MIDI, les actions de
  suite, et les tempos de scène qui changent le tempo du morceau. Les notes d'un emplacement lancé vont à l'instrument
  de la piste comme n'importe quelles autres notes, si bien qu'un clavier MIDI le joue toujours.

## Tonalité et accords {#key-and-chords}

Le morceau peut avoir une tonalité et une voie d'accords. Le reste de l'application les suit : le piano roll,
l'explorateur, les nouveaux accords et quelques outils. Ils ne changent le son du morceau qu'à travers les appareils
que vous demandez de les suivre (plus bas).

- **La tonalité du morceau.** Une tonique et une gamme (majeure, mineure, les modes, les gammes pentatoniques et les
  autres du piano roll ; jamais chromatique). Cliquez sur le champ Tonalité de la barre de transport, ou choisissez
  Transport > Tonalité du morceau..., pour ouvrir le sélecteur et la régler. Le champ montre la tonalité à la tête de
  lecture, il montre donc aussi un changement de tonalité une fois qu'on en a passé un. Sur une barre étroite, le
  champ disparaît et la liste « ... » a une ligne Tonalité du morceau....
- **Les changements de tonalité.** La voie de tonalité (Affichage > Voies et marqueurs > Voie de tonalité) se place
  au-dessus des pistes, sous les voies de tempo et d'énergie. Un clic sur la voie vide ajoute un changement de
  tonalité au temps aimanté, avec la tonalité déjà en vigueur à cet endroit ; un double-clic ouvre le sélecteur dessus
  (ou sur un nouveau) pour en choisir une autre. Faites glisser une étiquette pour la déplacer. L'étiquette du début
  est la tonalité du morceau. La tonalité à un instant donné est le dernier changement situé avant lui ou à cet
  instant, sinon la tonalité du morceau.
- **La voie d'accords.** Affichage > Voies et marqueurs > Voie d'accords. Un clic sur la voie vide y ajoute l'accord
  de tonique de la tonalité (mineur dans une tonalité mineure), long d'une mesure ou moins quand l'accord suivant est
  proche ; gardez le bouton enfoncé et faites glisser pour régler la longueur. Faites glisser un accord pour le
  déplacer, faites glisser son extrémité droite pour le redimensionner, double-cliquez dessus pour le changer. Les
  accords ne se chevauchent jamais : un déplacement ou un redimensionnement qui buterait sur l'accord suivant s'arrête
  avant. Échap annule un glissé, et chaque geste est une étape d'annulation. Le bouton droit sur un accord ou une
  étiquette liste Supprimer et Copier ; sur la voie vide, il liste Ajouter ici et, après une copie, Coller. Coller
  l'accord (Ctrl+Alt+V dans l'arrangement, ou la palette de commandes) place l'accord copié à la tête de lecture.
- **Entendre un accord.** Un clic sur un accord le joue un instant avec l'instrument de la piste de notes sélectionnée,
  ou une petite voix intégrée quand aucune n'est sélectionnée ; choisir un accord dans le sélecteur le joue aussi. Il
  reste muet pendant la lecture du morceau. Désactivez-le avec Jouer les accords au clic dans le menu du clic droit de
  la voie d'accords.
- **Le sélecteur.** La rangée Tonique, les rangées Qualité (ou les rangées Gamme pour une tonalité) et la rangée Basse
  choisissent un accord à la souris. Le champ Accord accepte un symbole : une lettre de tonique (A à G, en majuscule ou
  en minuscule) avec un dièse ou un bémol, une qualité comme m, min, -, maj7, M7, 7, m7b5, dim, dim7, aug, sus2, sus4,
  6, m6, 9, maj9, m9, add9, 11, 13 ou 5, et une note de basse facultative après une barre oblique : Am7, F#m7b5,
  Bbmaj7, Dsus4/A, C/G. Les boutons et le champ se suivent l'un l'autre, et un symbole qu'il ne sait pas lire est
  expliqué sous le champ tant qu'Appliquer attend. Retirer supprime l'accord, le changement de tonalité ou la tonalité
  du morceau.
- **Le piano roll suit la tonalité.** Un clip qui n'a pas de gamme propre montre la gamme de la tonalité du morceau au
  début du clip : la mise en évidence de la gamme, l'aimantation à la gamme et le repli fonctionnent avec elle, et la
  barre de gamme l'affiche. Une gamme que vous réglez sur le clip l'emporte toujours. Un nouveau clip de notes n'a pas
  de gamme, il suit donc le morceau jusqu'à ce que vous lui en donniez une.
- **Suivre la tonalité du morceau.** Le menu Gamme du piano roll a une case Suivre la tonalité du morceau, cochée pour
  chaque clip. Décochez-la et le clip n'est plus ni mis en évidence ni aimanté par la tonalité du morceau, sans gamme
  propre pour la remplacer (une gamme que vous réglez compte toujours). C'est une étape d'annulation par clic, et cela
  ne change que l'éditeur : les appareils qui suivent la tonalité du morceau (Tonalité et accords, le Quantificateur
  CV) continuent de la suivre pour les notes de ce clip, car une note qui arrive à un appareil ne dit pas de quel clip
  elle vient.
- **Les accords dans le piano roll.** Le menu Tampon d'accord a Accord du morceau : le crayon dépose l'accord de la
  voie d'accords à l'endroit où vous dessinez (une seule note là où la voie n'a pas d'accord), avec sa note de basse
  sous l'accord. Ajuster les notes aux accords (dans le menu Accords) déplace chaque note sélectionnée qui sort de
  l'accord à sa position vers la note d'accord la plus proche, un ex æquo allant vers le bas, et jamais sur une note
  déjà présente. Les notes déplacées apparaissent d'abord en contours, avec Appliquer et Annuler dans une barre en haut
  du piano roll (Entrée applique, Échap annule) ; Appliquer est une étape d'annulation.
- **Les appareils qui suivent le morceau.** Tonalité et accords peut prendre sa gamme dans la tonalité du morceau
  (Source de la gamme : morceau, changements de tonalité compris) et son accord dans la voie d'accords (Source de
  l'accord : accord du morceau) : Suivre le tampon joue l'accord de la voie autour de toute touche que vous
  pressez, Suivre l'aimantation déplace chaque touche vers la note d'accord la plus proche, et Redéclencher refait la
  voix des touches que vous tenez quand l'accord change. La Source de l'Arpégiateur joue l'accord de la voie (accord
  du morceau) ou aimante les touches tenues dessus (tenues + accord du morceau) ; avec Selon les touches désactivé, il
  tourne tout seul chaque fois que le morceau joue un accord, à partir de l'Octave de l'accord. Le Quantificateur CV
  peut quantifier sur la tonalité du morceau. Un appareil qui suit affiche une étiquette MORCEAU avec l'accord ou la
  tonalité à la tête de lecture. Les rendus sonnent exactement comme la lecture.
- **Les accords d'un fichier MIDI.** Importer un fichier MIDI comme morceau lit aussi les symboles d'accords qui y sont
  écrits (événements de texte, de paroles ou de marqueur comme Am7 ou C/G, chacun durant jusqu'au suivant) vers la
  voie d'accords, et son armure comme tonalité du morceau quand le morceau n'en a pas, le tout dans l'unique étape
  d'annulation de l'import. Fichier > Importer > Détecter les accords d'après les notes (désactivé par défaut, gardé
  jusqu'à ce que vous quittiez) ajoute une estimation pour un fichier qui ne nomme aucun accord : à chaque temps,
  chaque classe de hauteur compte selon la durée et la force de ses notes, comparée aux mêmes formes d'accords que
  Détecter les accords dans l'audio, la note la plus grave servant de basse. Les symboles d'accords écrits dans le
  fichier l'emportent toujours sur l'estimation.
- **Détecter la tonalité du morceau.** Transport > Détecter la tonalité du morceau lit chaque clip de notes et règle
  la tonalité qu'il trouve, en une étape d'annulation : plus une note est longue, plus elle compte. La ligne d'état dit
  à quel point la réponse était nette ; Annuler remet l'ancienne tonalité. C'est une estimation, et elle ne trouve que
  le majeur et le mineur naturel. Un morceau sans notes mais avec des clips audio est lu à partir de son audio, et
  Transport > Détecter la tonalité dans l'audio écoute toujours l'audio : les clips audio sélectionnés, ou tous les
  clips audio, dix minutes au plus, sur un thread de travail.
- **Détecter les accords dans l'audio.** Sélectionnez des clips audio (ou réglez la boucle sur la partie voulue) et
  choisissez Transport > Détecter les accords dans l'audio..., ou le même élément du menu du clic droit d'un clip
  audio. Le programme écoute sur un thread de travail (ANNULER l'arrête) et ouvre un panneau avec les accords entendus
  dessinés au-dessus de leurs mesures ; un accord dont il n'est pas sûr est estompé. CHANGEMENTS laisse un accord
  changer à chaque temps, à chaque demi-mesure ou à chaque mesure ; ACCORDS choisit Simple (triades seulement) ou
  Complet (septièmes et sixtes aussi, quand elles sont nettement là) ; ACCORDS AVEC BASSE ajoute la note de basse
  quand ce n'est pas la fondamentale (C/G). Chaque changement s'affiche aussitôt, sans réécouter. REMPLACER LA PLAGE
  place les accords sur l'étendue que couvrent les clips, en remplaçant les accords qui s'y trouvent ; COMBLER LES
  VIDES garde les accords déjà dans la voie et remplit les trous. Quand le morceau n'a pas de tonalité, une case règle
  aussi la tonalité vers laquelle l'audio tend. C'est une étape d'annulation dans les deux cas. Cela marche mieux sur
  une partie claire de piano, de guitare ou de pad ; la batterie et un mixage chargé le font deviner davantage, et un
  enregistrement un peu haut ou un peu bas (A = 432, par exemple) est entendu juste.
- **L'explorateur.** Tapez key:song dans la recherche de l'explorateur de fichiers pour voir les boucles marquées de la
  tonalité du morceau (les boucles d'usine portent un tag comme A minor). Un morceau sans tonalité ne filtre rien.
  key:minor trouve les tags qui contiennent ce mot.
- **Enregistrement.** La tonalité, les changements de tonalité et les accords ne sont enregistrés que s'ils sont
  réglés, sous forme de champs facultatifs qu'une version plus ancienne du programme ignore avec un avertissement
  (format de projet 45).

## Audio vers notes {#audio-to-notes}

Audio > Audio vers notes... transforme les clips audio sélectionnés en clips de notes, sur une nouvelle piste ou sur la
piste de notes sélectionnée. MODE choisit ce qu'il faut écouter : Avec hauteur (une voix), Batterie ou Polyphonique
(accords), qui suit une partie de piano ou de guitare à plusieurs notes à la fois. VOIX SIMULTANÉES plafonne le nombre
de notes qui sonnent ensemble (1 à 6, 4 par défaut), et la sensibilité, la note la plus courte et la plage de notes
fonctionnent comme pour une seule voix. Les notes polyphoniques sont une ébauche à retoucher, pas une transcription :
un mixage dense, une guitare saturée ou deux notes à l'octave peuvent perdre une note ou en ajouter une.

## Séparation des stems {#stem-separation}

Faites un clic droit sur un clip audio et choisissez **Séparer les stems** (aussi dans la palette de commandes,
`audio.separate_stems`, sans touche par défaut) pour le scinder en voix, batterie, basse et tout le reste.
Sélectionnez d'abord un clip audio. Une boîte de dialogue demande comment séparer (voir plus bas) et quels stems créer (les quatre sont cochés) et s'il
faut **Couper le son du clip d'origine** (activé). Chaque stem devient une nouvelle piste audio juste sous la piste du
clip, nommée d'après le clip (« Verse Vocals », « Verse Drums »...), avec une copie du clip au même endroit qui a le
même décalage, le même gain, les mêmes fondus et le même warp mais joue le fichier du stem ; les quatre stems
s'additionnent pour redonner le clip là où les modèles entendent quelque chose. L'ensemble est une étape d'annulation,
et les fichiers de stems vont dans le dossier audio du projet comme n'importe quel audio rendu.

- **Deux méthodes.** La boîte de dialogue propose **Intégrée (rapide)**, par défaut, et **Spleeter 4 stems
  (téléchargement, ~146 Mo)**. Votre choix est retenu. La séparation intégrée n'a besoin de rien ; le modèle est
  facultatif et n'est demandé qu'une fois.
- **La séparation intégrée.** C'est une séparation rapide par traitement du signal, pas un modèle appris : il n'y a donc
  rien à télécharger et rien ne quitte votre ordinateur. La batterie est la partie percussive d'une séparation
  harmonique/percussive, la basse est la partie harmonique sous 150 Hz environ, la voix est la partie harmonique
  au-dessus qui se trouve au centre de l'image stéréo, et le reste est ce qui reste, si bien que les quatre stems
  s'additionnent pour donner le clip. La boîte de dialogue dit « Séparation par traitement du signal : attendez-vous à
  un peu de fuite entre les stems. ».
- **Le modèle Spleeter (facultatif).** Un séparateur appris, créé par Deezer Research, aux stems plus propres que la
  séparation intégrée (la grosse caisse reste hors de la basse, une guitare au centre hors de la voix), au prix d'un
  téléchargement unique et de plus de temps. La première fois que vous le choisissez et que vous appuyez sur
  **Séparer**, une boîte de dialogue dit ce qui est téléchargé (le fichier `4stems.tar.gz` de Deezer lui-même, dans la
  version Spleeter v1.4.0, sans modification), d'où il vient (GitHub, `github.com/deezer/spleeter`), sa taille (environ
  146 Mo, conservé dans le dossier de données de l'application sous `models/spleeter-4stems/`), sa licence (MIT, citée
  comme ses auteurs l'énoncent : leur article dit que le code source et les modèles pré-entraînés sont distribués sous
  licence MIT, leur README que le code est sous licence MIT) et que les modèles ont été entraînés sur des données
  internes de Deezer, dont les conditions ne sont pas publiées. **Télécharger** le récupère avec une barre de
  progression et **Annuler** (rien ne reste sur le disque après une annulation ou un échec) puis sépare ; **Non**
  garde la séparation intégrée. Rien n'est téléchargé avant que vous appuyiez sur Télécharger et rien sur vous ni sur
  votre musique n'est envoyé. Le fichier est vérifié (taille et somme de contrôle) après le téléchargement et avant
  chaque utilisation ; un fichier abîmé n'est pas utilisé et la boîte de dialogue propose de le télécharger de nouveau.
  Rien d'autre que ce bouton ne peut le télécharger.
- **Ce que fait et ne fait pas le modèle.** Il entend jusqu'à 11 kHz environ : ce qui est au-dessus (cymbales, air)
  n'est pas séparé et reste dans le stem Autre, qui est le mix moins les trois autres, si bien que les quatre stems
  s'additionnent toujours pour donner le clip. Le résultat diffère un peu d'un ordinateur à l'autre (il n'est pas
  identique bit à bit), mais un projet ne relance jamais le modèle : les stems sont des fichiers audio. Il est plus
  lent que la séparation intégrée : un morceau de 3 minutes prend environ 13 secondes (plus 1,5 seconde pour charger le
  modèle) avec ses quatre réseaux sur quatre threads sur un ordinateur de bureau à 16 cœurs en version release, et
  environ 33 secondes sur un seul thread. Il demande environ 0,9 Go de mémoire libre pour un morceau de 3 minutes ; il
  fait tourner les quatre réseaux l'un après l'autre quand la mémoire est juste, et le dit puis s'arrête quand il reste
  moins de 0,7 Go environ. La barre de progression et Annuler fonctionnent comme pour la séparation intégrée, Annuler
  agissant en un patch d'environ 12 secondes de musique.
- **Vitesse et mémoire.** Elle tourne sur un thread de travail avec une progression et Annuler pendant que le morceau
  continue de jouer. Un morceau stéréo de 3 minutes prend quelques secondes dans une version release ; le travail se
  fait par morceaux de 20 secondes, un long fichier n'a donc pas besoin de plus de mémoire pour la séparation. Le même
  clip donne toujours les mêmes stems.
- **Limites.** Attendez-vous à des fuites : une grosse caisse fuit dans la basse, une queue de caisse claire ou un
  charleston dans les autres stems, une guitare ou un synthé au centre dans la voix, et les queues de réverbération
  sont partagées entre les stems. Un fichier mono n'a pas d'image stéréo pour distinguer la voix du reste, sa voix n'est
  donc que la bande de 200 Hz à 5 kHz, à un poids plus faible (la boîte de dialogue le dit). Tout le fichier du clip
  est séparé, pas seulement la partie que joue le clip. Un fichier mono donne des stems mono ; avec plus de deux canaux,
  les deux premiers sont utilisés. Un clip sur une piste gelée est refusé, ainsi que plusieurs clips à la fois.

## Rendre des canaux et des clips {#bouncing-channels-and-clips}

- **Rendre les canaux en pistes.** Sélectionnez des canaux ou des bus dans la table de mixage, puis Mixer > Rendre les
  canaux. Chaque tranche sélectionnée est rendu sur tout le morceau (plus la queue tant que Geler avec la queue est
  activé) dans un clip sur une **nouvelle piste audio** juste après la piste de la tranche, qui porte son nom (« Lead
  (bounce) »). L'entrée à cocher **Couper les originaux** (activée par défaut, retenue pour la session) coupe les canaux
  et les bus rendus dans la même étape d'annulation que les nouvelles pistes : le morceau sonne pareil juste après et un
  seul Annuler ramène les originaux ; décochez-la pour les laisser jouer, et une tranche déjà coupée reste comme elle
  est. Les trois entrées choisissent le signal : **Rendre les canaux en pistes** prend
  la tranche telle qu'elle sonne (fader et panoramique appliqués), **(avant le fader)** prend tout ce que fait la tranche sauf
  son fader et son panoramique (ses inserts, sa dynamique, son égaliseur, sa compression parallèle et sa largeur sont
  pris en compte), et **(secs)** prend la source du canal avant la tranche. Un bus n'a que le premier signal. Le rendu
  est celui de l'export des stems, sur un thread de travail avec la progression dans la barre d'état et Annuler le
  gel pour l'arrêter : une tranche rendue est donc le même audio que son stem, au bit près, avec ou sans le bac à sable des
  plugins (le clip est relevé de 3 dB pour annuler le panoramique central de son nouveau canal : la piste joue au niveau du stem). Une tranche muette est laissée de côté et nommé ; toutes les nouvelles pistes forment une seule étape d'annulation.
  Une modification du tempo ou de la mesure pendant le rendu le jette.
- **Rendre un clip en échantillon.** Piste > Rendre > **Rendre le clip dans un sampler** rend les clips sélectionnés
  d'une piste à travers son instrument et ses inserts (comme Rendre sur place) en un échantillon : le sampler
  sélectionné du rack le prend comme nouvelle zone, et sans sélection un nouveau sampler est ajouté avec l'échantillon
  sur son clavier, en une seule étape d'annulation.
- **Rendre un clip en fichier.** Piste > Rendre > **Rendre le clip en fichier WAV...** écrit le même rendu dans un
  fichier WAV 32 bits flottant sur le disque (rien n'est ajouté au morceau).
- **Le tempo dans les fichiers exportés.** Un fichier WAV issu de l'export du morceau, de la boucle ou des stems porte
  le tempo au début de la plage, le nombre de temps quand la plage en fait un nombre entier, la mesure et la tonalité
  dans le bloc `acid` ; un fichier AIFF les porte dans un bloc `basc` et une note comme `120 BPM`. Un sampler ou un
  éditeur qui lit ces blocs propose le fichier à son tempo, et l'import du fichier dans Atomik Rack retrouve le tempo
  (et cale la boucle sur le morceau). Les fichiers FLAC n'ont pas de tempo.
- **Fichiers M4A.** Un fichier M4A (AAC ou Apple Lossless) s'importe comme tout autre fichier audio, depuis la boîte
  d'import, un glisser-déposer ou le navigateur.

## Mode voix {#vocal-mode}

L'éditeur de clip audio (double-clic sur un clip audio, ou F8) a un mode Voix pour un clip à une seule voix à la fois :
un chanteur, une basse, un lead. Appuyez sur VOIX dans sa barre d'outils, ou sur 3.

- **Les notes.** L'éditeur écoute le clip et trouve ses notes ; le pied de l'éditeur montre l'avancement et ANNULER (ou
  Échap) l'arrête. Ce n'est pas enregistré : cela est refait à l'ouverture du clip, et rapidement pour un clip qu'il
  vient de voir. SENS - et + trouvent moins ou plus de notes. Un clip sans hauteur nette (batterie, bruit, accord)
  affiche « No pitched notes found in this clip ».
- **La grille.** La forme d'onde devient une grille de demi-tons avec des touches de piano à gauche, estompée derrière
  les notes. Quand le morceau a une tonalité, sa gamme est allumée. Chaque note est une barre de son début à sa fin à sa
  hauteur, avec la courbe de hauteur qui la traverse : l'originale pâle, le résultat vif.
- **Sélectionner.** Cliquez sur une note ; Maj-clic en ajoute ou en retire une ; faites glisser sur la grille vide pour
  tracer un cadre. Ctrl+A sélectionne tout.
- **Déplacer la hauteur.** Faites glisser une note vers le haut ou le bas : les notes sélectionnées se déplacent par
  demi-tons entiers. Maintenez la touche d'outil alternatif (Alt, Ctrl sur macOS) pour les déplacer librement, en
  cents. Échap pendant le glissé les remet en place.
- **Déplacer dans le temps.** Faites glisser une note de côté : deux marqueurs de warp sont épinglés à son début et à sa
  fin et déplacés ensemble, si bien que la note bouge et que l'audio de part et d'autre s'étire. Un clip sans warp
  l'a activé au tempo du morceau.
- **CORRIGER** amène le centre de chaque note sélectionnée au demi-ton le plus proche ; avec **GAMME** activé et une
  tonalité du morceau, à la note de la gamme la plus proche. **APLATIR** redresse la dérive de hauteur des notes
  sélectionnées de la quantité indiquée à côté (faites glisser le nombre vers le haut ou le bas, 100 % donne une ligne
  droite) ; un vibrato est conservé. **RÀZ** supprime les retouches des notes sélectionnées, ou de toutes les
  notes quand aucune n'est sélectionnée. Chacun est une étape d'annulation, de même que chaque glissé.
- **Le pied de l'éditeur** nomme la première note sélectionnée (E3, par exemple) avec son écart au demi-ton le plus
  proche en cents, avant et après la retouche, et sa dérive.
- **Le son.** Les retouches sont épinglées à l'audio, elles restent donc avec leurs notes quand le tempo ou les
  marqueurs de warp changent, une coupe garde chacune dans le morceau qui contient le début de la note, et une
  jonction garde les deux. Le clip est rendu avec elles en arrière-plan (le clip affiche CALC en attendant et joue sans
  les retouches jusqu'à la fin) ; le rendu, Rendre sur place, Geler et Exporter les entendent toujours. La
  transposition garde le caractère de la voix (ses formants) : elle travaille sur une note à la fois, elle convient donc
  à une voix et non à des accords.
- **Enregistrement.** Les retouches sont enregistrées avec le clip, sous forme de champ facultatif qu'une version plus
  ancienne ignore avec un avertissement (format de projet 45).

## Mode comp {#comp-mode}

Un clip qui a plusieurs prises (enregistrement en boucle, ou enregistrement par-dessus un clip) les garde dans un
groupe de prises, et l'arrangement affiche le bandeau de comp sous la voie. L'éditeur de clip audio a le même comp dans
une vue plus grande et exacte : ouvrez une prise ou le clip compilé et appuyez sur COMP dans sa barre d'outils. La voie
de comp, en haut, montre quelle prise joue où (un trou est un silence), et dessous chaque prise a une voie avec sa forme
d'onde, la plus récente en haut ; les parties d'une prise que le comp joue sont teintées.

- **Écouter une prise.** Appuyez sur la voie d'une prise pour l'entendre depuis le pointeur jusqu'au relâchement, telle
  qu'elle est dans son fichier. Rien ne change.
- **Choisir.** Faites glisser sur la voie d'une prise pour mettre la plage glissée de cette prise dans le comp. La
  coupure reçoit un fondu enchaîné, de 10 ms au départ ; FONDU ENCH - et + changent sa longueur pour les suivantes (le
  bandeau de comp de l'arrangement règle le fondu enchaîné d'une coupure existante). La plage reste sélectionnée.
- **Touches.** Haut et Bas déplacent la plage sélectionnée vers la prise du dessus ou du dessous ; sans plage, ils
  déplacent la voie sélectionnée. Cliquez sur la voie de comp pour sélectionner le tronçon qui y joue. Échap pendant un
  glissé ne choisit rien.
- **Aplatir le comp.** APLATIR LE COMP rend le comp dans un nouveau fichier audio du dossier audio du projet et
  remplace le groupe de prises par un clip de ce fichier, en une étape d'annulation. Le rendu se fait en arrière-plan
  (le même que celui dont se sert Joindre les clips de fichiers différents) avec le gain, les fondus et l'enveloppe de
  chaque prise et les fondus enchaînés aux coupures, avant les effets d'insert de la piste. Les prises partent avec le
  groupe : Annuler les ramène.
- Chaque choix, et Aplatir le comp, est une étape d'annulation. Le mode comp demande des prises audio : un groupe de
  prises de notes le dit.

## Garder les formants {#keep-formants}

Le mode Vue d'ensemble de l'éditeur de clip audio a trois commandes pour un clip warpé en mode Tonal (réglez le mode
dans le panneau de warp). Elles sont enregistrées avec le clip, et le rendu, Rendre sur place, Geler et Exporter les
entendent.

- **GARDER LES FORMANTS** garde l'enveloppe spectrale du son (ses formants, le caractère d'une voix ou d'un
  instrument) là où elle était pendant que le clip est transposé, de sorte qu'un accord transposé ou un clip entier ne
  se change pas en voix de souris ou de géant. Cela marche sur n'importe quelle matière, là où la transposition du mode
  Voix demande une seule voix à la fois.
- **DÉCALAGE** déplace les formants seuls, jusqu'à 12 demi-tons de chaque côté, avec GARDER LES FORMANTS activé : une
  voix plus grave ou plus brillante à la même hauteur.
- **LIEN STÉRÉO** garde la phase entre la gauche et la droite pendant que le clip est étiré, pour que l'image stéréo
  reste. Il est désactivé pour les clips faits avant qu'il existe, afin que leur son ne change pas.

L'enveloppe est déplacée dans le tampon rendu. Tant que le tampon est encore en cours de rendu, l'aperçu en direct joue
le clip avec les formants qui suivent la hauteur, comme avant.

## Panneaux de mesure {#meter-panels}

Cliquez sur le petit bouton **FFT** dans le coin supérieur droit de la plaque de nom d'un canal, d'un bus ou du master
dans la console pour ouvrir son panneau de spectre (cliquez dessus à nouveau pour le fermer ; le bouton est allumé tant
qu'un panneau de cette tranche est ouvert). Faites un clic droit sur le bouton pour choisir le spectre ou le
phasemètre. Le menu d'une tranche ou d'un appareil plugin dans le rack a aussi **Afficher le spectre** et **Afficher le
phasemètre**. Un panneau avec le dessin des appareils d'analyse s'ouvre au-dessus de la fenêtre ; rien n'est ajouté au
morceau. Il montre la sortie de la tranche après son fader (pour un appareil plugin : sa sortie après le contournement),
on le déplace en le faisant glisser par son titre, on peut en ouvrir plusieurs, et il se ferme avec la tranche ou
l'appareil auquel il appartient. Faites glisser la poignée de son coin inférieur droit pour l'agrandir, ou appuyez sur
le carré à côté de la croix de fermeture (ou double-cliquez sur le titre) pour remplir la fenêtre ; recommencer le
remet en place. Les panneaux ne sont pas enregistrés.

- **Spectre.** Les flèches de TAILLE font passer la FFT de 1024 à 65536 points : plus grande, elle montre plus de détail
  et bouge plus lentement. Quand le pointeur est sur le tracé, une lecture indique la fréquence, la note la plus proche
  et le niveau à cet endroit. **MAINTIEN** garde les crêtes sous forme d'une ligne fine qui descend lentement ; cliquez
  sur le tracé pour la relancer. Un panneau plus grand dessine une trace plus fine, plus d'étiquettes de fréquence et
  l'échelle en dB. Le bouton **RÉF** ouvre une liste : une autre tranche, ou la piste de référence, dessinée comme
  seconde courbe sur la trace pour pouvoir comparer les deux. La piste de référence est dessinée au niveau où elle est
  entendue (le gain calé et le trim). L'appareil Spectre a le même bouton RÉF sur son tracé, et garde son choix dans
  le projet.
- **PRÉ et POST.** La pastille à côté des flèches de taille prend la tranche avant son fader (PRÉ) ou après (POST, par
  défaut), pour voir ce que fait le fader. Un appareil plugin est pris avant le plugin ou après.
- **Grandes tailles.** Les deux plus grandes tailles demandent plus d'historique que ce qu'une tranche garde : la
  première fois qu'un panneau en choisit une, la tranche reçoit un tampon de 1 Mio pour cela, et une fenêtre qui n'est
  pas encore remplie montre ce qu'elle a.
- **Phasemètre.** Le goniomètre des images les plus récentes, la corrélation sous forme d'une barre et d'un nombre, et
  le niveau de chaque côté.
- **Coût.** Une tranche n'écrit que ce que lit le panneau tant qu'un panneau est ouvert ; sans aucun panneau ouvert, le
  thread audio ne fait rien de plus, et un rendu est identique au bit près.

## Pistes de référence {#reference-tracks}

Table de mixage > Référence contient jusqu'à 16 fichiers de référence par morceau, une touche pour basculer entre le
mixage et la référence sélectionnée, et le panneau Références et Zone de décision. Pendant que vous écoutez une
référence qui suit la tête de lecture, déplacer la tête de lecture déplace la référence à la même position du morceau,
et le saut en arrière à la fin d'une boucle pendant que le morceau joue avec la boucle activée fait de même ; une
référence avec son propre début (Démarrer à la position de la tête de lecture) reste où elle est. La rangée **TRIM** du
panneau ajoute jusqu'à 12 dB de chaque côté au niveau calé, 0,1 dB par clic (1 dB avec Maj), et est enregistrée avec la
référence. **CALER SUR LA SÉLECTION** mesure le volume sonore du mixage et de la référence sur la sélection de temps (ou
la boucle, quand rien n'est sélectionné) et règle le niveau calé d'après eux ; désactivez puis réactivez Caler sur le
niveau de référence pour revenir au calage lent de la section la plus forte.

## Commande par webcam {#webcam-control}

La webcam peut tourner un bouton : cliquez sur un bouton, un curseur ou un fader (sur un panneau du rack, dans le
panneau de paramètres, sur une tranche de la console ou dans la fenêtre propre d'un plugin), pincez le pouce et l'index
devant la caméra et tournez le poignet comme un bouton. La dernière commande sur laquelle vous avez appuyé est la
**cible de la caméra** : elle porte une petite lentille et un anneau tant que la caméra est allumée, c'est un état de
vue (jamais enregistré avec un projet) et supprimer son appareil l'efface.

- **L'allumer.** Le bouton CAM de la barre de transport (quand la barre a la place ; le menu `...` l'a aussi),
  Affichage > Panneaux > Caméra et la commande `camera.toggle` (sans touche par défaut). La caméra est éteinte tant que
  vous ne l'allumez pas, et elle est de nouveau éteinte quand vous l'éteignez, quand vous quittez et à la moindre erreur
  de caméra. La première fois, les modèles de la main manquent, et une boîte de dialogue dit ce qui est téléchargé (deux
  fichiers, 7,8 Mo), d'où (le nom d'hôte), que rien sur vous ni sur votre ordinateur n'est envoyé et que les images de
  la caméra restent en mémoire. Rien n'est récupéré avant que vous appuyiez sur Télécharger ; il montre la progression,
  Annuler l'arrête et un échec dit pourquoi, avec Réessayer. Les fichiers sont vérifiés par une somme de contrôle, et un
  téléchargement échoué ou annulé ne laisse rien derrière lui. Réglages > Caméra > Supprimer les modèles téléchargés les
  supprime.
- **Le geste.** Un pincement ouvre un geste, chaque rotation tourne la cible, et relâcher le ferme : c'est une étape
  d'annulation, l'automation en mode Touch écrit tant que les doigts sont réunis, et cela fonctionne exactement comme un
  contrôleur MIDI assigné à la commande. Une rotation tourne la cible de son angle sur **Rotation pour toute la plage**
  (30 à 360 degrés, 150 par défaut) de sa plage ; avec **Réglage fin selon la distance** (activé par défaut) une main
  proche de la caméra la tourne moitié moins loin et une main éloignée sur toute la plage. Une commande à pas avance
  d'un pas pour chaque largeur de pas de rotation, et un pas n'est repris qu'après une largeur de pas entière dans
  l'autre sens, si bien qu'une main qui tremble ne la fait pas scintiller. Sans cible, un pincement affiche « Cliquez
  d'abord sur un bouton ».
- **La caméra comme contrôleur MIDI.** Réglages > Caméra > **Mode** choisit ce que font les mains : **Régler le bouton
  cliqué** (par défaut, ci-dessus), **Contrôleur MIDI** ou **Les deux**. Dans le mode Contrôleur MIDI, la caméra est une
  entrée nommée **Caméra** que l'apprentissage MIDI peut assigner à tout ce qu'il sait assigner aujourd'hui (un
  paramètre d'appareil ou de plugin, une commande de la table de mixage, le tempo, une touche de transport ou une
  commande) : armez une commande comme d'habitude, puis bougez la main. Ses messages ne quittent jamais l'application ;
  ils prennent le même chemin qu'un contrôleur matériel (apprentissage MIDI, liste des assignations MIDI, macros,
  modulation par une assignation). Une assignation apprise depuis la caméra est enregistrée comme n'importe quelle
  autre, s'affiche « Caméra, main droite rotation » avec son message dessous, et n'écoute que la caméra : un contrôleur
  matériel qui envoie le même numéro sur le même canal ne la pilote pas, et la caméra ne pilote pas une assignation qui
  écoute un port matériel ou n'importe quel port. Les commandes sont fixes : la main droite envoie sur le canal 1 et la
  main gauche sur le canal 2 (l'aperçu montre la main et son canal).

  | Commande | Message |
  | --- | --- |
  | Rotation en pinçant | Encodeur relatif, contrôleur 20 (complément à deux), un bouton sans fin avec un cliquet |
  | Pincement | Note 60, activée quand les doigts se touchent et désactivée quand ils s'ouvrent |
  | Hauteur de la paume | Contrôleur 21, 0 à 127 sur les 80 % centraux de l'image, le haut vaut 127 |
  | Paume à gauche et à droite | Contrôleur 22, même plage ; déplacer la main vers la droite (dans l'aperçu) l'augmente |
  | Proximité de la main | Contrôleur 23, d'une main éloignée (0) à une main proche de la caméra (127) |
  | Paume ouverte | Note 61, les quatre doigts écartés et le pouce dégagé de l'index pendant 300 ms |
  | Poing | Note 62, les quatre doigts repliés pendant 300 ms |
  | Pouce levé | Note 63, un poing dont le pouce se dresse au-dessus des articulations pendant 300 ms |
  | Index levé | Note 64, l'index levé et les trois autres doigts repliés pendant 300 ms |
  | Paix | Note 65, l'index et le majeur levés et les deux autres repliés pendant 300 ms |
  | Balayage à gauche, balayage à droite | Notes 66 et 67, activées et désactivées aussitôt : la paume balaie une demi-hauteur d'image de côté en 400 ms (gauche et droite comme l'aperçu les montre) |
  | Pad à deux mains | Contrôleurs 24 (gauche et droite), 25 (hauteur) et 26 (écartement) sur le **canal 3**, tant que les deux mains pincent |

  Une rotation apprise devient un encodeur sans fin (un tour complet du réglage de rotation balaie toute la plage d'une
  assignation au pas d'encodeur par défaut). Les contrôleurs n'envoient que lorsque leur valeur bouge d'un pas de 1 ou
  plus, au plus 60 fois par seconde chacun, à partir d'une position de paume lissée ; quand la main est perdue, ils
  gardent leur dernière valeur (pas de saut à 0) et les notes s'achèvent. **Les deux** tourne le bouton cliqué avec le
  pincement et la rotation et envoie les autres commandes ; le contrôleur de rotation n'est alors pas envoyé, de sorte
  qu'un seul geste ne pilote jamais deux cibles. Avec l'apprentissage MIDI armé (mode Apprentissage, ou APPRENDRE MIDI
  dans une fenêtre de plugin), la caméra envoie toutes ses commandes quel que soit le mode, un pincement ne tourne aucun
  bouton, et l'aperçu le dit, pour que vous puissiez apprendre une commande sans changer de mode. Dans le mode
  Contrôleur MIDI, l'aperçu montre six petites barres avec les valeurs en direct (rotation, hauteur, gauche et droite,
  proximité, pincement et paume).
- **Le pad à deux mains.** Pincez avec les deux mains : le milieu entre les mains est une position X/Y et la distance
  entre elles un troisième axe. Dans le mode **Régler le bouton cliqué**, le pad tourne les **deux** derniers boutons
  sur lesquels vous avez cliqué, le plus ancien avec le mouvement gauche-droite et le plus récent avec la hauteur,
  chacun à partir de là où il était quand vous avez pincé (déplacer les mains sur 80 % de l'image balaie une plage
  entière), de sorte que vous pouvez balayer ensemble la coupure et la résonance d'un filtre. Tout le geste à deux
  mains est une étape d'annulation. Avec moins de deux boutons cliqués, l'indicateur affiche « Cliquez d'abord sur deux
  boutons ». Dans le mode **Contrôleur MIDI**, le pad envoie les contrôleurs 24 à 26 sur le canal 3 (« les deux mains »,
  dans le tableau ci-dessus) : en absolu, au plus 60 fois par seconde chacun, gardant leurs dernières valeurs quand vous
  relâchez. Dans le mode **Les deux**, le pad tourne les boutons et n'envoie que son écartement. L'aperçu montre un
  réticule X/Y, avec un anneau aussi large que la distance entre vos mains, tant que le pad est actif.
- **Les gestes qui lancent des commandes.** La caméra connaît un petit ensemble fixe de gestes : **poing** (tous les
  doigts repliés), **paume ouverte**, **pouce levé**, **index levé** (l'index levé), **paix** (index et majeur levés) et
  **balayage à gauche ou à droite**. Réglages > Caméra > **Commandes de gestes** dit quelle commande chacun lance, pour
  l'une ou l'autre main, la gauche ou la droite : choisissez n'importe quelle commande dans la liste (elle a un champ de
  recherche, comme les raccourcis clavier), ou Aucune. **Le tableau est vide par défaut, rien ne se passe donc par
  surprise.** **Suggestion** remplit poing = Arrêt, paume ouverte tenue une seconde = Lecture et pouce levé =
  Enregistrer ; **Effacer** le vide. Un geste lance sa commande une fois à chaque fois que vous le faites (tenez la
  pose 300 ms ; la paume ouverte une seconde) et une nouvelle fois seulement après que votre main a changé de pose ;
  aucun geste ne se lance dans la demi-seconde qui suit une autre commande, et aucun ne se lance pendant que vous
  pincez. Une commande se lance exactement comme le ferait la touche qui lui est liée, avec les mêmes confirmations, et
  une commande qui ne s'applique pas dans la vue en cours le dit dans la ligne d'état. Les gestes arrivent aussi sous
  forme de notes (62 à 67, dans le tableau ci-dessus), l'apprentissage MIDI peut donc aussi les assigner.
- **Pour ce projet seulement.** Dans Réglages > Caméra, **À utiliser pour ce projet seulement** garde le mode et le
  tableau de gestes dans le projet ouvert au lieu de vos réglages : tant qu'il est activé, ces deux réglages modifient
  la copie du projet, les autres projets et vos réglages ne sont pas touchés, et le désactiver revient à vos réglages.
  Il est enregistré avec le projet (un champ facultatif, si bien que les versions plus anciennes ouvrent le projet et
  l'ignorent) et c'est une étape d'annulation.
- **Notes et pistes.** La caméra est un contrôleur, pas un instrument : une piste de notes qui écoute toutes les
  entrées ne reçoit jamais les notes de pincement et de paume ouverte, et vous pouvez les assigner à un interrupteur ou
  à une commande. Pour jouer avec elles volontairement, activez **Les notes de la caméra jouent l'instrument
  sélectionné** dans Réglages > Caméra : elles jouent alors l'instrument sélectionné (et enregistrent sur une piste
  armée) comme un clavier, sauf si une assignation qui consomme la note l'a prise. Les contrôleurs s'enregistrent comme
  automation en les assignant à un paramètre et en enregistrant la prise comme d'habitude.
- **L'aperçu.** Une petite boîte dans le coin inférieur droit de la fenêtre principale (Affichage > Panneaux > Aperçu
  de la caméra, ou son bouton de fermeture, `camera.preview`) : l'image de la caméra montrée comme un miroir avec les
  repères de la main dessus, l'état (PAS DE MAIN, MAIN ou PINCE), la cible et sa valeur pendant que vous pincez, et une
  info-bulle avec les images par seconde et les millisecondes que les modèles ont prises.
- **Le calibrage.** Si le bouton tourne trop peu, trop ou dans le mauvais sens, calibrez : Réglages > Caméra >
  **Calibrer**, Affichage > Panneaux > Calibrer la rotation de la caméra ou `camera.calibrate`. La caméra et l'aperçu
  s'allument et la boîte d'aperçu dit chaque étape : pincez et gardez la main immobile (1,5 seconde), continuez de
  pincer et tournez à droite aussi loin que c'est confortable puis tenez, ensuite tournez à gauche et tenez. L'écart
  entre vos deux extrémités devient **Rotation pour toute la plage**, le tremblement de votre main immobile fixe la
  zone morte (une rotation plus petite est ignorée, si bien qu'une main immobile ne dérive pas), et une rotation à
  droite que la caméra lit comme une rotation à gauche active **Inverser le sens de rotation**. Relâcher au milieu
  recommence ; la commande de nouveau annule ; rien ne change si elle ne se termine pas en 30 secondes. Pendant qu'il
  tourne, un pincement ne tourne aucun bouton.
- **Réglages.** L'onglet Caméra : la caméra (la liste est demandée avec Actualiser, ouvrir les réglages ne touche donc
  jamais une caméra), quelle main (l'une ou l'autre, la gauche ou la droite), le tour complet, **Inverser le sens de
  rotation**, **Calibrage de la rotation** (la zone morte et le bouton Calibrer), le réglage fin, **Détection du
  pincement** (à quel point un pincement peut être lâche ; elle ne change pas la rotation), l'aperçu, et les commandes
  de gestes. Ils sont enregistrés avec les autres réglages (`workflow.json`), sauf ce que **À utiliser pour ce projet
  seulement** garde dans le projet.
- **Confidentialité.** Les images ne vivent qu'en mémoire : elles ne sont jamais écrites sur le disque, journalisées,
  envoyées où que ce soit, mises dans un projet ni gardées après l'arrêt de la caméra, et un point allumé s'affiche
  chaque fois que la caméra tourne. Voir [Confidentialité](#privacy).

## Contrôleurs {#controllers}

Réglages > Contrôleurs > Configurer le contrôleur... apprend un contrôleur matériel d'après les messages qu'il envoie :
bougez chaque bouton et chaque fader, appuyez sur chaque touche, et passez ce qui manque au contrôleur. L'assistant
demande huit boutons, huit faders, le fader master, Lecture, Arrêt, Enregistrer, Boucle, Banque gauche, Banque droite
et, en dernier, Page précédente et Page suivante. Si le contrôleur a une sortie MIDI, l'assistant demande aussi si ses
boutons, faders et touches renvoient des valeurs (anneaux de LED, moteurs, touches allumées). Le résultat est un profil,
mémorisé sous le nom de port du contrôleur, et le contrôleur fonctionne la fois suivante où on le branche.

- **Boutons et pages.** Les huit boutons pilotent huit paramètres de l'appareil sélectionné (ou de l'appareil auquel la
  surface est verrouillée), dans l'ordre du panneau de l'appareil, sans l'interrupteur de contournement. La page 1 est
  formée des paramètres 1 à 8, la page 2 des paramètres 9 à 16, et ainsi de suite aussi loin que va l'appareil ; après
  la dernière page, on revient à la première. Page suivante montre la page suivante et Page précédente la précédente.
  Les deux sont facultatives dans l'assistant. Les commandes `controller.knob_page_next` et
  `controller.knob_page_prev` font la même chose et n'ont pas de touche par défaut (donnez-leur-en une dans
  Réglages > Clavier). La ligne d'état nomme la page quand elle change (« Knobs: Filter 9-16 »). La page revient à 1
  quand un autre appareil est sélectionné, sauf si le profil garde une page pour chaque appareil (voir plus bas). Un
  contrôleur à moteur ou à anneau de LED reçoit aussitôt les valeurs de la nouvelle page.
- **Reprendre les valeurs.** Quand un bouton ou un fader n'est pas là où est son paramètre (vous avez sélectionné un
  autre appareil, changé de page ou de banque, ou déplacé le paramètre à la souris), le bouger ne fait rien tant qu'il
  n'est pas à moins de 2 pour cent de la valeur ou ne la traverse pas, puis il reprend la main, si bien que le son ne
  saute jamais. Pendant qu'une commande attend, la ligne d'état dit dans quel sens la tourner (« Turn knob 3 up to pick
  up Cutoff »). C'est la même règle que l'apprentissage MIDI. Un encodeur relatif n'a rien à rattraper, un paramètre
  qui passe par des choix est réglé aussitôt, et un fader qui reçoit sa valeur en retour (un fader motorisé) est déjà en
  place, si bien qu'aucun d'eux n'attend.
- **Les deux options.** Reprendre les valeurs (activée pour un nouveau profil) et Garder la page de boutons par appareil
  (désactivée pour un nouveau profil, activée elle retient la page de chaque appareil pour la session) sont des cases à
  cocher de la dernière page de l'assistant et des pastilles dans Réglages > Contrôleurs tant que la surface fait
  tourner un profil. Elles sont enregistrées dans le fichier du profil ; un profil d'une version antérieure se lit avec
  les valeurs par défaut.
- **Pages de boutons d'usine.** Un type d'appareil qui a un réglage d'usine (le Poly Synth, le Compresseur, la
  Réverbération, l'Écho, le Délai stéréo et la Distorsion) place les paramètres les plus utiles sur les premières
  pages de boutons : sur le Poly Synth, la première page est la fréquence de coupure, la résonance, la quantité
  d'enveloppe du filtre, le mélange des oscillateurs, l'attaque et le relâchement de l'amplitude, le chorus et le
  niveau général. Les autres paramètres suivent dans l'ordre de l'appareil, rien n'est donc inaccessible. Un type
  d'appareil sans réglage d'usine garde son ordre.
- **Faders sensibles au toucher.** Un profil peut nommer un capteur de contact pour un fader (`fader_touch` avec
  l'indice du fader, ou `master_touch`), une note ou un contrôleur actif tant qu'un doigt est sur le fader. Le contact
  démarre et termine un toucher d'automation et une seule étape d'annulation, comme sur les surfaces à huit faders et
  en OSC. L'assistant ne les apprend pas ; ajoutez les entrées au fichier du profil.

## Routage MIDI, contrôle de machine et touches de l'ordinateur {#midi-routing-machine-control-and-computer-keys}

- **Table de routage.** Dans Réglages > Audio, sous les entrées MIDI, **Ajouter une route pour** une entrée clavier
  ajoute une ligne : les notes de cette entrée sur un canal (ou sur tous) jouent l'appareil du rack de ce nom, quel
  que soit l'appareil armé ou sélectionné. Cliquez sur l'appareil pour parcourir ceux du rack, sur **changer le
  canal** pour parcourir tous les canaux puis 1 à 16, sur **supprimer cette route** pour retirer la ligne. Deux
  claviers peuvent jouer deux appareils en même temps, et la même touche sur deux canaux joue deux notes. Un canal
  sans ligne joue l'appareil sélectionné comme avant. Une ligne nomme son appareil : elle suit cet appareil dans le
  projet ouvert, et un nom qu'aucun appareil ne porte laisse la ligne inactive. La table fait partie des réglages
  de l'application, pas du projet.
- **Numéro d'appareil du contrôle de machine.** Une entrée réglée sur **assignations seules** répond aux commandes
  de contrôle de machine (lecture, arrêt, enregistrement, positionnement). Sa pastille **MMC** (Réglages > Audio)
  parcourt tous les appareils (127, par défaut) puis les numéros 0 à 7 : avec un numéro, seules les commandes
  adressées à ce numéro ou à tous les appareils sont suivies, deux boîtiers sur deux ports ne déplacent donc pas
  tous deux le transport.
- **Touches de l'ordinateur dans l'apprentissage MIDI.** Armez une commande avec l'apprentissage MIDI et appuyez
  sur une touche (ou un accord comme Ctrl+Maj+F6) au lieu de bouger un contrôleur : la touche devient la source de
  l'assignation, affichée « Touche d'ordinateur Ctrl+Shift+F6 » dans la liste des assignations MIDI avec le port « Touches de
  l'ordinateur ». Une touche se comporte comme un pad : bascule, bouton momentané ou pas. Une touche qui est un
  raccourci du programme garde son raccourci et ne peut pas être apprise ; une touche apprise ne fait rien tant
  qu'un champ de texte a le clavier. Une assignation sur l'appareil actif agit sur l'appareil actif ; une assignation
  sur un appareil précis agit sur lui quel que soit l'appareil actif. La touche est enregistrée dans le projet comme
  toute assignation.
- **Tempo depuis une surface.** Un bouton ou un fader assigné au tempo, et les frappes du Tap Tempo, changent le
  tempo en une seule étape d'annulation pour tout le geste.

## Ducking {#ducking}

Pour qu'une piste s'efface sous une autre (une basse sous une grosse caisse, un pad sous une voix), faites un clic droit
sur l'en-tête de la piste et choisissez **Ducking depuis**, puis la piste à écouter. Le même sous-menu se trouve dans le
menu du clic droit de l'appareil de la piste dans le rack et dans le menu de tranche de la table de mixage (Ducking
depuis...), et dans Piste > Sidechain rapide.

- **Ce que cela fait.** Un Compresseur nommé « Duck from Kick » est ajouté à la fin des effets d'insert de la piste
  qui s'efface. Sa clé (l'entrée de sidechain) est la sortie de la Kick après son fader, si bien que la basse plonge
  quand la grosse caisse est mixée. Il est réglé sur un rapport de 4:1, 5 ms d'attaque, 120 ms de relâchement et un
  seuil de -24 dB. Le message dit quel bouton tourner : Seuil sur le Compresseur. Un seuil plus bas creuse plus profond,
  et un relâchement plus long laisse revenir la basse plus tard. Une annulation retire le compresseur et le câble de
  clé.
- **Pré-fader.** Ducking depuis (pré-fader) prend la clé avant le fader et le pan de la source (sa sortie parallèle),
  si bien que le ducking ne change pas quand vous baissez la source. Une source en mute ne donne pas de clé non plus,
  dans les deux cas.
- **La liste.** Les autres pistes sont listées par nom, chacune avec sa couleur ; les dossiers sont aplatis. Une piste
  qui est déjà une source est marquée « (ducking) ». Au-delà de trente pistes, la liste s'arrête et Plus... ouvre une
  fenêtre avec toutes les pistes.
- **De nouveau.** Faire un ducking depuis une piste dont la piste fait déjà le ducking n'ajoute rien : le compresseur
  est sélectionné dans le rack et le message dit « Already ducking from Kick ». Un ducking depuis plusieurs pistes
  ajoute un compresseur pour chacune.
- **Boucles.** Une piste ne peut pas faire de ducking depuis une piste qu'elle alimente, comme un bus dans lequel elle
  joue : la clé reboucherait. La ligne d'état le dit et rien ne change.
- **Supprimer le ducking.** Retire tous les compresseurs faits de cette façon (ils sont retrouvés par leur nom et leur
  câble de clé, renommer une piste ne casse donc rien) et les câbles de clé, en une étape. Renommer le compresseur pour
  qu'il ne commence plus par « Duck from » en fait un insert ordinaire que Supprimer le ducking laisse tranquille.
- **Pompage doux.** Une autre façon, plus légère, de faire respirer une piste : un outil Sidechain en mode pompage sur
  des noires, sans clé et sans autre piste. Il suit la position du morceau et le tempo.

## Écran de démarrage et modèles de genre {#start-screen-and-genre-templates}

L'écran de démarrage (Fichier > Écran de démarrage, et au lancement) liste Nouveau, Ouvrir, les modèles et les morceaux
récents. Les six premiers modèles sont livrés avec le programme : **Ambient**, **Hip-Hop Boom Bap**, **House**,
**Lo-fi**, **Synthwave** et **Techno**. Pointez-en un pour voir sa fiche (tempo, mesure et pistes), cliquez dessus pour
démarrer un nouveau morceau à partir de lui. Fichier > Nouveau depuis un modèle liste les mêmes modèles, suivis des
vôtres (seize au plus en tout). Un modèle s'ouvre comme un morceau sans titre, si bien qu'Enregistrer demande un
emplacement et que le modèle lui-même n'est jamais modifié.

Deux courtes visites partent de la fenêtre (une carte Visites guidées avec un bouton Premier morceau et un bouton
Premier beat) et du menu Aide. **Faites votre premier morceau** (Aide > Visite guidée)
passe par un instrument, des notes, une boucle, des percussions, un mixage, l'enregistrement et l'export. **Faites
votre premier beat** (Aide > Visite du premier beat) s'adresse aux faiseurs de beats : ajouter une Drum Machine,
programmer un motif d'au moins quatre frappes, régler le tempo, ajouter une basse avec un clip de quatre notes,
ajouter des accords (un clip avec un accord de trois notes, ou une Chord Wheel depuis Créer > Créer un player),
mettre les clips en boucle et exporter. Chaque visite ouvre un nouveau morceau et un petit panneau qui entoure la
commande dont parle l'étape et passe seul à la suivante quand vous l'avez faite ; Retour, Passer et Fermer sont
toujours là, et le panneau ne prend jamais le clavier. Une fois une visite fermée ou terminée, la fenêtre ne propose
plus les cartes d'elle-même ; la case au bas de la fenêtre, Afficher les visites, les ramène, et l'aide
lance l'une ou l'autre visite à tout moment.

- **Ce qu'il y a dedans.** Un tempo et une tonalité du morceau, huit sections sur une grille de 8 mesures sur 64
  mesures (Intro, Couplet ou Montée, Refrain ou Drop, Pause, Outro), montrées comme des plages dans l'arrangement. Six
  pistes nommées et colorées : une grosse caisse et le reste de la batterie (la boîte à rythmes avec les pads d'un kit
  d'usine), une basse, des accords ou un pad, un lead ou un arpège et une texture. Leurs clips sont les clips d'usine,
  ou de courts motifs dérivés d'eux, disposés pour que le morceau joue de la première à la dernière mesure, avec
  quelques sections laissées nues pour vos propres parties.
- **Le lanceur.** Quatre ou cinq scènes contiennent les boucles principales (intro, groove, accroche, pause), si bien
  que le lanceur est plein la première fois que vous l'ouvrez avec F10.
- **Le mixage.** Chaque piste se place près de -18 dBFS RMS (le gain d'entrée du canal règle le niveau, les faders
  restent près de l'unité). La basse a l'égaliseur de tranche activé et fait un ducking depuis la grosse caisse
  (Ducking depuis, voir Ducking). Deux envois alimentent une réverbération d'espace et un écho. Le master a un
  compresseur de colle et un limiteur avec un plafond de -1 dBTP, réglés pour que le morceau atterrisse près de
  -14 LUFS.
- **Les informations du morceau.** Fichier > Informations du morceau contient le titre, l'auteur (Atomik Rack factory)
  et une note sur la façon dont le modèle est construit et ce qu'il faut essayer.
- **Pas d'audio.** Un modèle n'utilise que les appareils du programme, il est donc petit et joue sur n'importe quelle
  machine.

## Morceaux d'un autre DAW {#songs-from-another-daw}

Fichier > Importer > Importer un morceau d'un autre DAW ouvre un morceau fait dans un autre programme et ajoute son
arrangement au morceau ouvert. Il lit les morceaux enregistrés par Reason 12, 13 et 14 (`.reason`, autonomes ou non :
l'audio que le morceau contient vient avec).

Le morceau est d'abord lu sans rien changer, et la fenêtre d'importation liste chaque piste qui a des clips :

- **La case** importe la piste ou la laisse de côté.
- **Dans le morceau** dit ce que la piste y joue : une tranche de la console pour une piste audio, un appareil ou un
  plugin pour les autres.
- **Joue dans Atomik** dit ce qu'elle reçoit ici. Une piste audio joue les enregistrements du morceau. Une piste de
  notes reçoit le même plugin quand il est installé (un VST3 par son identifiant, avec le son que le morceau a gardé
  pour lui ; un autre plugin par son nom, avec son son par défaut), sinon l'instrument intégré le plus proche ; les
  flèches parcourent le plugin et les instruments intégrés.
- **Reprendre le tempo, la mesure et la boucle du morceau** remplace la carte de tempo, les mesures et la boucle de ce
  morceau par celles du morceau importé. Laissez-la décochée pour garder les vôtres.

Importer ajoute les pistes cochées en une seule annulation : les clips de notes avec leurs notes, les clips audio sur la
même partie de leurs enregistrements (rangés dans le projet comme de l'audio importé), les rampes et paliers de tempo,
les changements de mesure et la boucle. La note sous la liste et la ligne d'état disent ce qui ne vient pas : les sons
et patchs des appareils (sauf ceux d'un VST3), les réglages de la console, les effets, l'automation autre que le tempo
et la mesure, les blocs, et les plugins qui ne sont pas installés.

## Partager un projet {#share-a-project}

Fichier > Partager le projet (dans le sous-menu Fichiers du projet, à côté d'Exporter l'archive du projet) envoie un
morceau à un ami ou à un collaborateur sous la forme d'un seul fichier qui s'ouvre partout. Le panneau a le **Titre**,
l'**Auteur** et une **Note** (ce sont les informations du morceau : PARTAGER les y écrit, en une étape d'annulation,
quand vous les avez changées) et trois cases à cocher :

- **Inclure un aperçu.** Une copie d'écoute de tout le morceau à -14 LUFS, faite par le même chemin qu'Exporter le
  morceau en fichier audio : un MP3 quand FFmpeg est configuré (Réglages > Vidéo), un fichier WAV 16 bits sinon. La
  ligne qui suit la case dit lequel.
- **Inclure les stems.** Un fichier WAV 24 bits par tranche de la table de mixage, issu de l'export des stems. Cela
  alourdit beaucoup le partage.
- **Inclure la liste des plugins.** Les plugins que le morceau utilise, avec leur éditeur et leur format, dans les
  crédits.

La ligne sous les cases dit ce que pèsera le partage (« This share will be about 12.3 MB ») ; elle prend la couleur
d'avertissement au-dessus de 500 Mo, et le message au démarrage du partage donne d'abord la taille. PARTAGER demande un
nom de fichier (`<titre>.atomikz`) et écrit le fichier sur un thread de travail, avec la progression dans la ligne
d'état et **Fichier > Fichiers du projet > Annuler l'archive du projet** pour l'arrêter ; une annulation ou un échec ne
laisse aucun fichier derrière lui. L'export d'archive de projet et le dépaquetage d'une archive affichent la même
progression, en pourcentage après ce qui s'exécute (« Writing Night Drive.atomikz 42% »), et s'arrêtent avec la même
commande.

Le fichier est une archive de projet (le même ZIP stocké qu'Exporter l'archive du projet, si bien que n'importe quel
outil ZIP l'ouvre) avec davantage dedans : le projet et chaque fichier audio qu'il utilise (pris dans le dossier du
projet, si bien que le destinataire n'a besoin ni de votre dossier audio ni de votre version de la bibliothèque
d'usine), `credits.txt` (titre, auteur, note, la date, la version du programme et les plugins avec éditeur et format,
pour que le destinataire sache ce qui manque), `preview.mp3` ou `preview.wav`, et le dossier `stems` quand il est
demandé.

**Ouvrir un partage.** Fichier > Ouvrir (ou un dépôt sur la fenêtre) accepte un fichier `.atomikz` : une boîte de
dialogue de dossier demande où le dézipper, en commençant dans `Shared` à côté du dossier de la bibliothèque (par
défaut `Documents/Atomik Rack/Shared`), le projet va dans un dossier de son propre nom (`Nom 2` quand celui-là existe ;
rien de ce qui existe n'est touché), s'ouvre après la question sur les modifications non enregistrées, et le panneau
Informations du morceau montre le titre, l'auteur et la note qu'a écrits l'expéditeur. `credits.txt` est dans le
dossier. Un plugin dont le morceau a besoin et que vous n'avez pas est listé comme l'est toujours un plugin manquant, et
le morceau joue avec un remplaçant. Une archive endommagée, une archive dont des entrées sortent de son dossier ou
qu'aucun partage ne contient, ou une archive qui dépasse les limites de taille, est refusée avant que rien ne soit
écrit.

## Copies de sauvegarde {#backup-copies}

En plus du fichier de projet, de ses versions et des instantanés de l'enregistrement automatique, Atomik Rack peut
garder une copie de sauvegarde de chaque projet enregistré dans un second dossier, par exemple sur un autre disque ou
dans un dossier que vous synchronisez ailleurs. C'est pour le jour où un disque tombe en panne. Réglages > Sauvegarde a
trois commandes : le **Dossier de sauvegarde** (Aucun tant que vous n'en choisissez pas un, avec **Choisir...** et
**Aucun**), **Garder** (combien de copies de chaque projet restent, 1 à 50, 10 par défaut ; Maj le change de dix) et
**Inclure l'audio** (activé par défaut).

Chaque enregistrement réussi, Fichier > Enregistrer, Enregistrer sous, Rassembler les fichiers et Déplacer le projet
aussi, copie alors le projet dans `<dossier de sauvegarde>/<nom du projet>/<nom du projet> <date et heure>.atomik`
(l'heure est en UTC, à la seconde, comme `Song 2026-11-10 093112.atomik`). Avec Inclure l'audio, les fichiers audio
qu'utilise le projet vont dans `<dossier de sauvegarde>/<nom du projet>/Audio/`. L'audio est nommé d'après son
contenu, si bien qu'un fichier n'est copié qu'une fois et que les enregistrements suivants l'y trouvent. La copie
tourne sur son propre thread de travail une fois l'enregistrement terminé : elle ne retarde jamais un enregistrement et
n'en fait jamais échouer un. Les instantanés de l'enregistrement automatique servent à la récupération après un plantage
et ne font pas de sauvegarde.

Quand il y a plus de copies que **Garder**, les plus anciennes sont supprimées. Un fichier audio ne part que si aucune
copie qui reste ne le nomme : chaque fichier de projet du dossier de sauvegarde du projet est lu d'abord, et si l'un
d'eux ne peut pas être lu, aucun audio n'est supprimé du tout. Les fichiers que vous y avez mis vous-même et qui ne sont
pas des copies de ce projet ne sont jamais touchés. Deux projets du même nom partagent un seul dossier dans le dossier
de sauvegarde, donnez-leur donc des noms différents.

Si une copie échoue (le dossier a disparu, le disque est plein), la ligne d'état dit `Backup failed: <la raison>` une
fois par session et tout échec suivant va seulement dans le journal ; l'enregistrement lui-même est bon et le suivant
réessaie.

**Fichier > Restaurer une sauvegarde...** liste les copies du projet ouvert, la plus récente d'abord, avec la date et la
taille de chacune. Choisissez-en une (Haut et Bas, un clic, puis RESTAURER ou Entrée ; un double-clic restaure aussitôt)
et elle s'ouvre comme un nouveau morceau non enregistré, comme un modèle : ce n'est jamais le fichier du morceau, si
bien que ni la copie ni le projet ne sont écrasés, et Enregistrer demande où la garder. La question sur les
modifications non enregistrées vient d'abord. Son audio vient du dossier `Audio` propre à la copie (une copie faite sans
Inclure l'audio s'ouvre avec son audio listé comme manquant, à relier de nouveau).

## Thèmes {#themes}

Atomik Rack a trois thèmes : **Sombre** (celui qu'il a toujours eu), **Clair**, et **Synthwave**, une nuit néon avec un
fond indigo profond, des accents magenta vif et cyan électrique, une grille magenta dans l'arrangement et des vumètres
qui passent du cyan au magenta puis à l'orange. **Réglages > Thèmes** les liste avec une rangée d'échantillons de
couleur chacun ; un clic sur l'un l'utilise aussitôt, dans chaque fenêtre et chaque panneau, et il est gardé pour le
prochain démarrage. Affichage > Thème a les mêmes choix (Sombre, Clair, Comme le système) et **Thème suivant**, qui
parcourt toute la liste, et **Gestionnaire de thèmes...** ouvre l'onglet. La rangée Thème de Réglages > Interface
montre le thème utilisé ; la faire défiler ramène à Sombre, Clair et Comme le système.

Vos propres thèmes sont des fichiers. Sous la liste :

- **Dupliquer** fait votre propre copie de n'importe quel thème, nommée « <nom> copy ». Sombre, Clair et Synthwave ne
  peuvent être ni modifiés ni supprimés, une copie est donc la façon de commencer.
- **Renommer** saisit un nouveau nom dans la rangée (Entrée le garde, Échap laisse l'ancien). Deux thèmes ne peuvent pas
  porter le même nom.
- **Supprimer** demande d'abord. Si le thème était utilisé, le choix revient à Sombre, Clair ou Comme le système.
- **Modifier...** ouvre l'éditeur de thème sur l'un de vos thèmes.
- **Importer...** prend un fichier de thème (`.json`), le vérifie et le copie dans le dossier des thèmes (avec un nombre
  après le nom si le nom est pris). **Exporter...** enregistre le thème sélectionné dans un fichier `.json` que vous
  pouvez partager.
- **Ouvrir le dossier des thèmes** montre le dossier dans le gestionnaire de fichiers : le dossier `themes` à côté de
  `settings.json`. Un thème est un fichier `.json` à cet endroit, et vous pouvez le modifier avec n'importe quel
  éditeur de texte (docs/EXTENDING.md, « Making a theme », donne le format).

Un fichier qui n'est pas un thème (ce n'est pas du JSON, il a une couleur qui n'est pas `#rrggbb`, ou c'est une version
plus récente du format) est ignoré au démarrage du programme, avec un message qui liste les fichiers et une ligne dans
le journal ; le fichier n'est jamais touché. Un thème qui omet une couleur la prend dans le thème intégré dont il part,
Clair ou Sombre.

### L'éditeur de thème {#the-theme-editor}

L'éditeur liste chaque couleur du thème par groupes (Arrière-plans, Texte, Accents, Vumètres, Arrangement, Rack et
Table de mixage). Chaque rangée a un échantillon et la couleur sous forme de texte :

- Cliquez sur l'**échantillon** pour ouvrir le sélecteur de couleur ; **Appliquer** donne la couleur à cette rangée.
- Cliquez sur le **texte hexadécimal** et tapez une couleur, `#rrggbb` ou `#rrggbbaa` quand la couleur est
  transparente. La rangée change dès que le texte est une couleur.
- **RÀZ** (montré sur une rangée qui diffère du thème dont elle part) remet la couleur à celle du thème de base.
- **ANNULER**, ou Ctrl+Z (Cmd+Z sur macOS), reprend le dernier changement ; l'historique dure jusqu'à la fermeture de
  l'éditeur.
- Haut et Bas passent à la rangée suivante, **ENREGISTRER** (Ctrl+S) écrit le fichier, et **FERMER** (Échap) l'écrit
  aussi quand quelque chose a changé.

Chaque changement se voit aussitôt dans tout le programme derrière l'éditeur, y compris dans la partie du thème
utilisé. Quand l'éditeur se ferme, le programme revient au thème utilisé. Les jetons de couleur :

| Groupe | Jetons |
| --- | --- |
| Arrière-plans | `background`, `rail`, `rail_hole`, `ear`, `panel_top`, `panel_bottom`, `back_top`, `back_bottom`, `plate`, `lcd`, `button`, `browser_bg`, `browser_row`, `tooltip_bg`, `error_bg`, `bevel_light`, `bevel_dark`, `section_line`, `ink`, `veil`, `dim` |
| Texte | `text`, `text_muted`, `on_accent`, `on_dark`, `on_error` |
| Accents | `highlight`, `focus`, `selection`, `warning`, `mute` |
| Vumètres | `meter_low`, `meter_mid`, `meter_high` |
| Arrangement | `lane`, `lane_alt`, `lane_auto`, `grid_bar`, `grid_beat`, `grid_sub`, `row_black`, `key_white`, `key_black` |
| Rack | `screw_light`, `screw_dark`, `knob_top`, `knob_bottom`, `knob_track`, `knob_pointer`, `jack_light`, `jack_dark`, `jack_hole`, `led_off`, `cable_audio`, `cable_cv`, `cable_notes`, `cable_insert`, `cable_send`, `cable_sidechain`, `cable_shadow` |
| Table de mixage | `io_connected`, `io_free`, `io_unavailable`, `clip` |

Outre les couleurs, un fichier de thème peut régler `dark` (texte clair sur surfaces sombres), `accent_saturation` et
`accent_lightness` (les couleurs que reçoivent les appareils et les pistes quand rien ne nomme les leurs ; celles de
Synthwave sont néon) et `corner` (le rayon des coins de panneau). Gardez le texte lisible : les thèmes intégrés gardent
leur texte courant à un contraste d'au moins 4,5 pour 1 contre chaque panneau, et un thème que vous faites n'est pas
vérifié.

Le thème utilisé est une préférence, pas une partie d'un projet : les morceaux ont le même aspect dans chaque thème, et
rien du thème n'y est enregistré.

## Fréquences d'échantillonnage et canaux audio {#sample-rates-and-audio-channels}

- **Fréquence du projet.** Un projet tourne à 44,1, 48, 88,2, 96 ou 192 kHz. Fichier > Nouveau à la fréquence démarre
  un projet à l'une d'elles, et Fichier > Convertir la fréquence amène le projet ouvert à une autre (chaque fichier audio
  utilisé par le projet est rééchantillonné dans le dossier du projet, les originaux restent, et le changement est une
  seule étape d'annulation). Tous les appareils, le moteur, les rendus et les exports fonctionnent aux cinq fréquences ;
  un rendu à 192 kHz est exactement aussi reproductible qu'un rendu à 48 kHz. L'audio déjà à la fréquence du projet est
  utilisé tel quel : un projet à 192 kHz contient donc quatre fois plus d'échantillons qu'un projet à 48 kHz. Les
  limites de mémoire sont comptées en échantillons et en octets, pas en secondes, et un long projet à haute fréquence
  peut être refusé sur une machine qui a peu de mémoire. Le périphérique
  audio doit proposer la fréquence du projet pour la jouer : sinon l'audio ne démarre pas et son message liste les
  fréquences que le périphérique accepte (un projet peut toujours être rendu et exporté à l'une des cinq).
- **Fréquences d'export.** La ligne FRÉQUENCE D'ÉCHANTILLONNAGE du panneau d'export propose PROJET, 44,1, 48, 88,2, 96 et
  192 kHz. Les fichiers MP3 et Opus s'arrêtent à 48 kHz et l'AAC à 96 kHz : le fichier est écrit à la fréquence la plus
  haute que son format accepte.
- **Désactiver des canaux.** Sur le panneau Audio I/O en haut du rack, cliquez sur la cellule d'un canal (le voyant et le
  vumètre au-dessus de son numéro) pour désactiver cette entrée ou cette sortie ; elle devient grise, et un nouveau clic la
  réactive. Une entrée désactivée lit du silence et une sortie désactivée envoie du silence, quoi qu'on y ait câblé, et quand
  les derniers canaux sont désactivés, le périphérique audio est ouvert avec moins de canaux (aucune entrée n'est ouverte
  quand toutes les entrées sont désactivées). Le choix est enregistré dans le projet et c'est une seule étape
  d'annulation. Un rendu ou un export l'ignore : il rend ce que fait le projet, pas ce que joue l'interface. Un projet
  avec un canal désactivé, ou à 88,2 ou 192 kHz, est au format de projet 50 et ne peut pas être ouvert par une version plus
  ancienne, qui dit quelle version il faut ; tout autre projet s'ouvre encore dans une version 49.
  Une sortie désactivée est montrée de la même façon ailleurs : sa prise au dos du panneau Audio I/O est assombrie et
  indique « off », et une tranche de la console qui joue vers une paire Audio I/O dont un canal est désactivé grise son
  sélecteur de sortie et y écrit « désactivée ». Dans le menu du sélecteur, une paire dont les deux canaux sont désactivés est grisée et ne peut pas être
  choisie (sa ligne porte « désactivée : silencieuse » et la pointer en donne la raison) ; une paire dont un seul canal
  est désactivé reste choisissable et porte « à moitié désactivée ». Une tranche qui joue déjà vers une paire devenue
  désactivée la garde, affichée en grisé avec un point d'avertissement.

## Charge CPU {#cpu-use}

Le programme chronomètre en permanence chaque appareil du rack sur le thread audio ; le coût est faible (environ un
demi pour cent d'un rappel de 64 images pour cent appareils) et il ne change jamais le son. Ce qu'il montre est la part
du temps audio qu'un appareil utilise : 100 % signifie que l'appareil seul prend autant de temps que l'audio qu'il
produit.

- **Sur les appareils.** Affichage > Afficher la charge CPU des appareils (désactivé au départ, puis conservé pour le démarrage suivant) place un
  petit chiffre sur la plaque de nom de chaque appareil du rack, comme `3.2%` (une décimale sous 10 %, pourcentage
  entier au-dessus), moyenné sur une seconde environ. Un conteneur montre la somme des appareils qu'il renferme. Un
  chiffre au-dessus de 25 % prend la couleur d'avertissement du thème.
- **Sur la table de mixage.** Avec le même interrupteur activé, chaque tranche de canal montre le total de sa piste dans
  le coin supérieur droit de la plaque de nom : l'instrument, le canal et ses effets d'insert.
- **La ligne d'état.** Posez le pointeur sur la ligne d'état au pied de la fenêtre : l'info-bulle donne la charge du
  moteur et son pic, puis les cinq appareils les plus lourds avec la piste à laquelle chacun appartient et son propre
  pic (maintenu deux secondes). Un plugin dans son propre processus compte le temps que le programme attend après lui.
- **Le conseil.** Quand la charge du moteur reste au-dessus de 70 % pendant cinq secondes alors que le morceau joue, une
  carte au-dessus de la ligne d'état dit quelle piste utilise le plus de CPU, comme « Track Bass uses the most CPU
  (41%). Freeze it? ». Geler lance Geler la piste dessus (Dégeler l'annule) ; Pas maintenant ferme la carte. Chaque
  piste n'est suggérée qu'une fois au plus par morceau, et une piste gelée ou sans clips n'est jamais suggérée.

## Plugins {#plugins}

Options > Gestionnaire de plugins est l'endroit où trouver, organiser et réparer les plugins tiers (VST3 et CLAP).
L'activation des plugins, les dossiers d'analyse et le bac à sable restent dans Audio > Plugins.

- **Le tableau.** Une rangée pour chaque plugin que l'analyse a trouvé : nom, éditeur, format, catégorie (ce que le
  plugin dit être : instrument, effet ou effet de notes), état, fichier et heure de sa dernière analyse. Un fichier dont
  l'analyse a échoué est aussi une rangée, avec sa raison dans l'état. Cliquez sur un en-tête de colonne pour trier,
  encore pour inverser. La colonne des étoiles trie les favoris d'abord.
- **Recherche et filtres.** Le champ de recherche trouve un mot dans le nom, l'éditeur, le chemin ou un tag. Les quatre
  boutons à côté parcourent leurs choix à chaque clic : format (tous, VST3, CLAP), état (tous, OK, échoué, non pris en
  charge, en quarantaine, désactivé), catégorie et tag.
- **Choisir des rangées.** Un clic choisit une rangée, Ctrl (Cmd sur macOS) en bascule une, Maj choisit une plage et
  Ctrl+A toutes les rangées affichées. Les boutons agissent sur les rangées choisies.
- **Favoris.** Cliquez sur l'étoile d'une rangée, ou appuyez sur Espace dessus. Dans le navigateur d'appareils, les
  plugins étoilés viennent d'abord, dans un groupe Favoris et en haut de leur genre.
- **Tags.** Tapez un tag dans le champ Tag et appuyez sur Ajouter un tag (ou Entrée) : les plugins choisis le reçoivent.
  Les tags du premier plugin choisi sont listés à côté du champ ; cliquez sur l'un pour le retirer. Dans le navigateur
  d'appareils, tapez `#` et le début d'un tag dans le champ de recherche pour lister les plugins qui l'ont. Les tags
  sont les mêmes mots que dans l'explorateur de fichiers.
- **Désactiver.** Masque les plugins choisis du navigateur et des menus. Un projet qui utilise un plugin désactivé le
  charge toujours, et Activer fait réapparaître le plugin.
- **Quarantaine.** Un plugin dont le processus se termine, ou qui ne peut pas être chargé, trois fois de suite est mis
  en quarantaine : il est masqué comme un plugin désactivé et un message le dit une fois. Un processus que l'application
  a arrêté parce qu'il ne répondait plus depuis des secondes n'est pas un plantage et ne compte pas. Une instance qui
  se termine sans faute, ou un chargement qui réussit, remet le compte à zéro. Réessayer sort les plugins choisis de la
  quarantaine (et analyse de nouveau les fichiers échoués).
- **Apprendre dans la fenêtre du plugin.** Chaque fenêtre d'éditeur de plugin a une fine bande ancrée à son bord
  supérieur (dessous quand la fenêtre est en haut de l'écran) : le nom du plugin, APPRENDRE AUTOMATION, APPRENDRE MIDI,
  ce qui s'est passé en dernier et un bouton de fermeture. Choisissez un mode, puis bougez n'importe quelle commande
  dans l'interface propre du plugin. APPRENDRE AUTOMATION montre la voie d'automation de ce paramètre dans
  l'arrangement, en ajoutant une voie vide quand il n'en a pas ; APPRENDRE MIDI attend une commande matérielle et
  l'assigne à ce paramètre (la bande dit lequel : `Cutoff ← CC 21 ch 1`). Le mode reste actif pour la commande
  suivante ; cliquez sur le bouton allumé ou sur le bouton de fermeture, appuyez sur Échap dans la fenêtre principale,
  fermez l'éditeur ou activez l'apprentissage MIDI pour l'arrêter. Le menu du clic droit de l'appareil plugin et la
  palette de commandes ont Apprendre l'automation depuis la fenêtre du plugin et Apprendre le MIDI depuis la fenêtre du
  plugin. Là où la bande ne peut pas être affichée (une session Wayland), le panneau de paramètres (PARAMS) a les deux
  mêmes boutons, et un toucher sur l'une de ses rangées fonctionne de la même façon.
  Un plugin qui offre des préréglages (préréglages CLAP, fichiers de préréglages, listes de programmes d'un plugin VST3)
  a aussi sur la bande `<`, le nom du dernier préréglage chargé et `>` : les flèches chargent le préréglage précédent et
  le suivant, et un clic sur le nom ouvre la liste sous la forme d'une petite fenêtre sous la bande : une zone de
  recherche (tapez pour réduire la liste) et les préréglages, avec le dernier chargé en surbrillance. Cliquez un
  préréglage, ou utilisez Haut, Bas et Entrée, pour le charger en une seule étape d'annulation ; Échap ou un clic à
  l'extérieur ferme la fenêtre. Là où le système ne peut pas l'afficher, la liste apparaît à la place dans le panneau
  PARAMS. Un bouton BYPASS après les boutons d'apprentissage écarte le plugin du trajet du signal et le remet en service
  (une seule étape d'annulation ; allumé tant qu'il est contourné). Sur une bande étroite, le nom du préréglage
  disparaît d'abord, puis les flèches, puis BYPASS, pour que le texte d'état reste lisible.
- **Comparaison A/B sur tous les appareils.** Un appareil peut garder deux réglages complets, A et B, et passer de l'un à
  l'autre pour comparer deux sons. Sélectionnez un appareil et choisissez **Comparer A/B de l'appareil** (menu contextuel
  ou palette de commandes ; pas de touche par défaut) : le premier passage démarre la comparaison avec B copie de A, puis
  chaque passage met l'autre réglage en place en une seule étape d'annulation (Annuler traverse un passage et la lettre
  suit). **Copier A vers B** (« Copier B vers A » tant que B est actif) range les réglages actifs dans l'autre case sans
  toucher à l'appareil. La fenêtre d'un plugin a une bascule `A|B` sur sa bande (à gauche des flèches de préréglage ; sur
  une bande étroite elle disparaît juste après le nom du préréglage), et la plaque d'un appareil intégré montre une
  petite pastille `A` ou `B` tant qu'il est comparé : un clic bascule. Les réglages d'un plugin sont d'abord lus dans le
  plugin ; un plugin qui ne peut pas les remettre (trop volumineux, ne répond pas) refuse avec un message et rien ne
  change. Les deux cases n'existent que dans la session : une chanson enregistrée contient les réglages actifs, comme
  avant, et l'autre case est abandonnée quand l'appareil est supprimé ou remplacé et quand une chanson est ouverte ou
  créée. Ce n'est ni le test A/B à l'aveugle (un test d'écoute d'un effet contre son contournement) ni le Comparer A/B
  de la table de mixage, qui compare des mixages entiers.
- **Programmes VST3.** Un plugin VST3 dont les unités offrent des listes de programmes les montre dans son menu de
  préréglages, groupés par liste, avant ses fichiers `.vstpreset`. En choisir un règle le paramètre de changement de
  programme de l'unité, comme le ferait un changement dans l'éditeur propre du plugin.
- **Câbles en avance.** Quand Table de mixage > Aligner les retours est désactivé, un câble audio qui arrive à un
  appareil plus tôt qu'un autre câble vers ce même appareil (une clé de sidechain issue d'une source à latence, par
  exemple) reçoit un point ambre au dos du rack. Survolez le câble pour voir le retard en échantillons et en
  millisecondes ; activer Aligner les retours met les câbles en phase et le point disparaît.
- **Réanalyser.** Tout réanalyser analyse de nouveau chaque dossier de plugins, Réanalyser la sélection seulement les
  fichiers des rangées choisies. L'analyse tourne en arrière-plan : le panneau montre où elle en est et le même bouton
  devient Annuler.
- **Afficher dans le dossier.** Ouvre le gestionnaire de fichiers sur le fichier de la première rangée choisie.
- **Où c'est gardé.** Les favoris, les tags, les plugins désactivés et la quarantaine sont enregistrés sous l'id propre
  du plugin dans `plugins_user.json` à côté du fichier de réglages, ils restent donc avec un plugin déplacé vers un
  autre dossier. Un fichier manquant ou endommagé se lit comme vide.

## Plugins ARA {#ara-plugins}

L'ARA (Audio Random Access) est un moyen pour un plugin de travailler sur l'audio de vos clips : il lit l'audio du clip,
garde sa propre édition et rend le son édité. Atomik le prend en charge pour les plugins VST3 et CLAP, qui tournent
dans le bac à sable comme les autres plugins. Un plugin qui a un volet ARA s'affiche `VST3 ARA` ou `CLAP ARA` dans le
navigateur d'appareils et dans le gestionnaire de plugins.

- **Éditer un clip.** Sélectionnez un ou plusieurs clips audio, puis choisissez Audio > Éditer avec
  un plugin ARA et le plugin (la même liste est dans le menu contextuel d'un clip). Les clips qui jouent un même
  fichier partagent une édition, chacun comme une région. L'éditeur du plugin s'ouvre avec les clips sélectionnés : ce
  que vous sélectionnez dans l'arrangement est la sélection que voit le plugin. L'audio doit être à la fréquence
  d'échantillonnage du projet, un clip qui a des éditions de hauteur ne peut pas être édité et un clip appartient à un
  seul plugin ARA ; le message dit quel est le cas.
- **Le son.** Le son du plugin est rendu à l'avance et le clip joue ce rendu à la place de son fichier. Le gain, les
  fondus, l'enveloppe, les fondus enchaînés, l'inversion, la boucle et le warp s'y appliquent ensuite, comme à
  n'importe quel fichier, et la forme d'onde montre ce qui est joué. Pendant qu'un rendu se fait, le clip affiche CALC
  et joue le rendu déjà fait. Le rendu, Rendre sur place, Geler, Séparer les stems, Exporter et le lanceur de clips
  entendent l'édition, sans avoir besoin du plugin.
- **Enregistré dans le projet.** Les rendus sont gardés dans le projet comme de l'audio ordinaire, avec les données du
  plugin à côté, si bien que le projet se joue et s'exporte sans le plugin. Un plugin qui n'est pas installé affiche
  MANQUANT et les clips jouent leurs rendus enregistrés. Un enregistrement attend en arrière-plan les rendus encore en
  cours : un avis montre où ils en sont, et ENREGISTRER enregistre avec les rendus tels quels (ceux qui ne sont pas
  finis sont enregistrés périmés et refaits à l'ouverture du projet). L'export d'archive de projet, le partage et
  l'enregistrement comme modèle emportent les données du plugin et les rendus ; l'éditeur se rouvre avec le zoom et le
  défilement qu'il avait.
- **Ce que disent les pastilles.** Un clip audio édité par un plugin ARA porte un petit repère ARA. PÉRIMÉ veut dire
  que le clip joue un rendu précédent ; MANQUANT que le plugin n'est pas installé ou est désactivé ; ÉCHEC qu'il n'a pas
  pu suivre le morceau ; PLANTÉ que son processus s'est arrêté (les clips jouent leurs derniers rendus, et quelques
  secondes plus tard le plugin est rechargé une fois de lui-même depuis ses dernières éditions enregistrées ; un
  deuxième plantage dans les cinq minutes vous attend) ; NE RÉPOND PLUS qu'il est vivant et ne répond pas. Pointez une pastille pour voir le nom du plugin et la raison qu'il a donnée.
- **Autres commandes.** Ouvrir l'éditeur ARA ouvre l'éditeur de l'édition du clip sélectionné. Détacher l'édition ARA
  (garder le son) transforme les clips en clips ordinaires sur le son qu'a fait le plugin ; Détacher l'édition ARA
  (rétablir l'original) leur fait rejouer leur propre fichier. Rendre l'édition ARA unique donne une édition à chacun
  des clips qui en partagent une. Recharger le plugin ARA relance un plugin après un échec ou un plantage. Chacune est
  une étape d'annulation ; les quatre dernières sont dans les mêmes menus.
- **Le transport.** Un plugin peut demander de lancer, d'arrêter et de déplacer la tête de lecture et de régler la
  boucle. Audio > Plugins a l'interrupteur Les plugins ARA peuvent commander le transport (activé par défaut).

## Fenêtres {#windows}

Le rack et la table de mixage peuvent quitter la fenêtre principale (Affichage > Panneaux > Détacher le rack et
Détacher la table de mixage, ou en fermant leur fenêtre pour les remettre). La barre de menus principale est en haut de
chacune de ces fenêtres, la même barre que dans la fenêtre principale : les mêmes menus, les mêmes coches et les mêmes
éléments estompés, si bien qu'une commande est toujours à un clic de la fenêtre où vous travaillez.

- **Sur quel panneau agit une commande.** Une commande qui agit sur « le panneau qui a les touches » agit sur le panneau
  de la fenêtre dont vous avez utilisé la barre. Édition > Tout sélectionner, Copier, Couper, Coller, Dupliquer et
  Supprimer agissent sur les appareils du rack dans la fenêtre du rack et sur les tranches de la table de mixage dans la
  fenêtre de la table de mixage. Les raccourcis clavier fonctionnent dans chaque fenêtre comme avant.
- **Un seul menu ouvert.** Un seul menu est ouvert à la fois. Ouvrir un menu dans une fenêtre ferme celui qui est ouvert
  dans une autre, et un menu se ferme quand sa fenêtre perd le focus. Tant qu'un menu est ouvert, les flèches, Début,
  Fin, Entrée et Échap le commandent, dans quelque fenêtre qu'il soit ; il n'y a pas de raccourcis Alt ou par lettre
  pour les titres de menu.
- **Taille.** Une fenêtre avec la barre n'est jamais plus étroite que la barre. La taille et la place de la fenêtre sont
  enregistrées comme avant.
- **Vumètre d'enregistrement.** Affichage > Vumètre d'enregistrement ouvre une petite fenêtre avec un grand vumètre
  d'entrée pour chaque piste audio armée : une barre gauche et une barre droite (une seule pour une entrée mono), le
  pic maintenu en dB et un voyant d'écrêtage qui reste allumé jusqu'à un clic sur la ligne. Il lit la même entrée,
  après le gain d'entrée, que le vumètre de l'en-tête de la piste. Sans piste armée, il le dit. La place et la taille
  de la fenêtre sont conservées.
- **Grand vumètre.** Affichage > Grand vumètre montre un grand vumètre à deux canaux au-dessus du rack, et Affichage >
  Détacher le grand vumètre le déplace dans une fenêtre à lui. Ses flèches parcourent les paires de canaux Audio I/O,
  VU, PPM et CRÊTE choisissent la balistique, et ses boutons règlent le repère de maintien et la référence VU. Pointez
  l'un de ses contrôles pour une infobulle, ou activez le mode Aide pour l'explication plus longue, dans sa fenêtre aussi.
- **Conservé pour le démarrage suivant.** Affichage > Afficher la charge CPU des appareils, Affichage > Grand vumètre et les choix du grand
  vumètre (la paire, VU, PPM ou PEAK, le repère de maintien et la référence VU) sont gardés dans l'état de l'interface : ils sont
  comme vous les avez laissés.
- **Pas de barre.** Les petites fenêtres (Égaliseur à spectre, Clavier de piano, Vidéo, Vumètre d'enregistrement) et le navigateur détaché n'ont
  pas de barre de menus. Sur macOS, la barre de menus est celle du système, en haut de l'écran, et les fenêtres n'en
  dessinent aucune.

## L'assistant {#the-assistant}

L'assistant est désactivé tant que vous ne l'avez pas configuré ; désactivé, rien ne tourne, rien n'est envoyé et aucun
client réseau n'existe. Sa page est **Réglages > Assistant** (la dernière page de la barre latérale).

- **Désactivé et activé.** L'interrupteur en haut. L'activer demande un fournisseur ; la première fois que vous appuyez
  sur Appliquer, le programme pose la question ci-dessous avant d'envoyer quoi que ce soit.
- **Fournisseurs.** Ajoutez Anthropic (Claude), OpenAI, Ollama, LM Studio, un serveur llama.cpp ou une adresse
  personnalisée compatible OpenAI. Le préréglage remplit le nom et l'adresse (modifiable pour les serveurs de cet
  ordinateur et pour l'adresse personnalisée ; le simple `http` n'est accepté que pour cet ordinateur, toute autre
  adresse doit être en `https`). Aucun n'est choisi à votre place. **Utiliser ce fournisseur** désigne celui qui sert ;
  **Retirer le fournisseur** l'oublie, ainsi que sa clé.
- **La clé.** Collez-la dans le champ de clé et appuyez sur Entrée ou **Enregistrer la clé** : elle va dans le magasin de
  clés du système (le Gestionnaire d'informations d'identification sous Windows, le Trousseau sous macOS) et le champ
  n'affiche plus que des points. Elle est en écriture seule : **Remplacer** et **Retirer** sont les seules actions
  possibles ensuite, et elle n'est jamais enregistrée dans un réglage, un projet, un journal ni le presse-papiers. Là où
  il n'y a pas de magasin de clés (Linux, pour l'instant), les clés ne sont gardées que pour la session, et la page le dit.
- **Modèle et Tester la connexion.** **Tester la connexion** demande au fournisseur la liste de ses modèles et, pour un
  serveur de la famille OpenAI dont le modèle est choisi, vérifie s'il appelle des outils. Le test tourne en arrière-plan,
  remplit la liste des modèles (cliquez un modèle pour le choisir) et dit ce qu'il a trouvé. Pour Claude, le modèle
  commence à `claude-opus-5-5` ; la liste propose aussi `claude-sonnet-5-5`. Un test est une requête comme une autre :
  elle est dans le journal des envois, et elle pose d'abord la question ci-dessous si vous n'y avez pas encore répondu.
- **Gratuit et privé.** Ollama ou LM Studio avec un modèle qui prend en charge l'appel d'outils tourne sur cet ordinateur
  sans frais et n'envoie rien au loin. Le programme ne nomme aucun modèle et n'en télécharge aucun.
- **Coût.** La page affiche les totaux de la session et du mois (requêtes, jetons, dollars) et la table des prix, avec un
  prix que vous pouvez fixer pour n'importe quel modèle. Il n'y a aucune limite : le coût est affiché et n'arrête jamais
  une requête. Un modèle sans prix n'affiche que des jetons, et un serveur de cet ordinateur ne coûte rien.
- **Ce qui est envoyé.** **Anonymiser les noms** envoie les pistes, appareils et clips comme Piste 3, Synthé 2 ;
  **Travailler pendant la lecture** (activé par défaut) laisse l'assistant travailler pendant la lecture.
- **Historique des conversations.** **Par projet** garde la conversation de chaque projet dans le dossier de données du
  programme (jamais dans le fichier du projet) ; **Ne rien garder** l'oublie. **Effacer l'historique** supprime ce qui est
  gardé.
- **Journal des envois.** Combien de jours (30 par défaut) et combien de mégaoctets (50) le journal garde ; **Vider le
  journal** le vide.

**La question avant l'envoi.** La première fois que l'assistant enverrait quelque chose à un fournisseur, et chaque fois
que l'adresse de ce fournisseur passe à un autre hôte, une boîte dit qui reçoit les requêtes et où, quel modèle, ce qui
est envoyé par défaut (vos messages, un résumé en texte du morceau, les notes des clips qu'il demande, les chiffres de
ses analyses), ce qui n'est jamais envoyé par défaut (l'audio, les chemins de fichiers, les états de plugins, l'auteur,
l'e-mail et l'adresse web du morceau, tout ce qui concerne l'ordinateur), que les conditions du fournisseur et sa
conservation des données s'appliquent, où la clé est gardée et comment le coût est affiché. **Oui, j'accepte** est
gardé pour ce fournisseur et cet hôte (et peut être retiré dans Réglages > Assistant) ; **Non** laisse l'assistant
désactivé. Rien n'est jamais envoyé à un hôte dont vous n'avez pas accepté l'envoi.

**Aide > Journal des envois de l'assistant.** Chaque requête, la plus récente en premier : l'heure (UTC), qui l'a reçue,
le modèle, ce qu'elle contenait, ce qui est parti et revenu, les jetons et le coût. Sélectionnez une ligne pour lire la
requête exactement comme elle a été envoyée, clé masquée. **Exporter...** écrit les entrées dans un fichier, **Effacer**
vide le journal. Les entrées plus anciennes que les jours réglés, ou au-delà de la taille réglée, sont supprimées, les
plus anciennes d'abord.

**Le panneau Assistant.** Quand l'assistant est activé, **Affichage > Panneaux > Assistant** (`Ctrl+Maj+A`, `Cmd+Maj+A`
sur macOS) affiche son panneau à droite de la fenêtre, à gauche des colonnes Historique d'annulation et Panneau de
piste. **Affichage > Panneaux > Détacher l'assistant** le met dans une fenêtre à part (fermer cette fenêtre le remet
dans la fenêtre principale), comme le rack, la console et le navigateur. Tant que l'assistant est désactivé, le
panneau et ses commandes ne font rien ; activé mais sans fournisseur configuré ni accepté, le panneau le dit et
**Ouvrir les réglages** mène à la page.

- **Lui parler.** Tapez dans la zone du bas puis Entrée (Maj+Entrée passe à la ligne) ou **Envoi**. Chaque message est
  une requête que vous lancez : l'assistant ne peut pas en lancer une tout seul, une seule tourne à la fois par
  projet, et six au plus démarrent par minute. Sa réponse arrive au fil de l'eau en texte simple ; une adresse dans une
  réponse n'est que du texte et n'est jamais ouverte. Une ligne discrète dessous liste les outils utilisés (**A lu le
  morceau · A rédigé une proposition**), et chaque requête affiche ce qu'elle a coûté, en jetons et en dollars (ou
  **cet ordinateur** pour un serveur local), avec les totaux de la session et du mois sous la zone. Rien n'est jamais
  arrêté à cause du coût.
- **Pastilles de contexte.** Au-dessus de la zone, **Sélection : 1 clip** et **Boucle : mesures 9-16** disent ce qui
  accompagne votre message en plus du résumé du morceau : ce que vous avez sélectionné et la plage de boucle. Le **×**
  d'une pastille la laisse de côté pour le prochain message.
- **Inclure l'audio.** À gauche d'Envoi, une case désactivée à chaque nouveau message et qui ne reste jamais cochée :
  elle se décoche après chaque envoi. Cochée, **Envoi** commence par rendre la plage sur un fil d'arrière-plan et
  montre au-dessus de la zone ce qui va partir (`Audio : master, mesures 25-40, 3,1 Mo`) ; rien n'est envoyé tant que
  vous n'appuyez pas de nouveau sur **Envoi**, et **Annuler** (ou Échap) remet votre message dans la zone. La plage est
  la boucle tant que la pastille de boucle est active, sinon le temps sélectionné dans l'arrangement, sinon le morceau
  depuis la mesure sous la tête de lecture, et jamais plus de 30 secondes. C'est le master, ou les canaux sélectionnés
  dans la table de mixage tant que la pastille de sélection est active. Un fournisseur qui entend l'audio reçoit un
  clip WAV mono 16 kHz de cette plage ; un fournisseur qui ne lit que les images (Claude) reçoit un spectrogramme du
  même rendu (le temps de gauche à droite, la fréquence vers le haut sur une échelle logarithmique de 40 Hz à 16 kHz,
  la luminosité est le niveau, environ 30 Ko). Un fournisseur qui ne prend ni l'un ni l'autre laisse la case
  désactivée, et le survol dit pourquoi. Un plugin non installé joue sous la forme de sa doublure. L'audio part avec
  cette seule demande : il n'est pas gardé dans la conversation, et le journal des envois montre le genre, la plage et la
  taille (`audio 3.1 MB bars 25-40`), jamais le son. Aucun autre message ne porte jamais d'audio.
- **Demander comment.** Demandez comment le programme fonctionne (« à quoi sert le mode aide ? », « où est la
  boucle ? ») et l'assistant répond d'après ce manuel, la référence des appareils et l'aide de chaque contrôle, pas de mémoire,
  et dit où : la réponse cite des sections sous la forme **Manuel : Le mode aide**, affichées comme des liens sous
  elle. Cliquez-en un et le manuel intégré s'ouvre à cette section. Une section qui n'existe pas est affichée en texte
  simple, jamais en lien. « À quoi sert ceci ? » marche d'où vous êtes : l'assistant connaît le panneau qui avait le
  clavier, ce que vous avez sélectionné et, en mode aide, le contrôle que le pointeur a expliqué en dernier. Il répond
  dans la langue de l'interface (français ou anglais). Tant qu'aucun fournisseur n'est configuré et accepté, la zone
  devient une recherche dans le manuel : tapez une question et les sections qui correspondent reviennent sous forme
  des mêmes liens, sans rien envoyer au loin.
- **Demander à propos de ce que vous cliquez.** Clic droit sur un clip, un en-tête de piste, un appareil du rack, une
  sélection de clips, les notes du piano roll ou un espace vide d'une voie (ou une plage de temps sélectionnée) : le menu
  se termine par **Demander à l'assistant**. Son sous-menu ne liste que ce qui convient à l'élément cliqué, toujours avec
  les mêmes mots : **Faire une variation** (un clip de notes ou des notes : elle arrive en prise sur la même plage, donc
  l'original reste), **Remplir ce vide** (une plage vide : une partie qui s'accorde avec ce qui l'entoure, placée dans
  cette plage seulement), **Resserrer** (le timing seulement : les notes restent les notes), **Plus sombre** et **Plus
  brillant** (le timbre, avec les appareils intégrés de la piste), **Expliquer ceci** (une réponse tirée du manuel, avec
  ses liens, sans rien proposer) et **Personnalisé...**. **Personnalisé...** ouvre une boîte d'une ligne à l'endroit du
  clic, avec la cible en pastille au-dessus de la ligne (`clip c4`, `mesures 9-16 sur Basse`) : Entrée envoie, Échap ou
  un clic à l'extérieur la ferme. Le résultat apparaît à côté de l'endroit où vous avez demandé, en petite carte : la
  réponse qui arrive au fil de l'eau, ou le titre et le résumé de la proposition avec **Pré-écoute**, **Accepter** et
  **Rejeter**, et **Ouvrir dans le panneau** ; la même requête et la même carte sont dans le panneau Assistant, et les
  boutons font exactement ce que font ceux du panneau. Fermer la petite carte (le **x**) laisse la carte dans le
  panneau, et la petite carte fonctionne panneau fermé. **Édition > Demander à l'assistant à propos de la sélection**
  (`Ctrl+Maj+L`, `Cmd+Maj+L` sur macOS) ouvre la même boîte pour ce que le panneau qui a les touches a sélectionné : les
  notes du piano roll, l'appareil du rack, ou les clips, la plage de temps ou la piste de l'arrangement. L'entrée n'est
  pas dans les menus tant que l'assistant est désactivé ; activé mais sans fournisseur configuré ni accepté, elle ouvre
  Réglages > Assistant (ou la question avant l'envoi). Une demande est une requête comme un message : mêmes question,
  limites et journal des envois, et elle laisse de côté les pastilles de sélection et de boucle du panneau, parce que
  l'élément cliqué est la cible.
- **Arrêt.** **Arrêt** (le bouton Envoi pendant qu'une requête tourne) ou Échap dans la zone termine la requête
  immédiatement ; ce que l'assistant n'avait pas fini n'est pas gardé. Quand une requête se termine autrement, le
  panneau le dit en clair : clé refusée (vérifiez-la dans Réglages > Assistant), trop de requêtes (avec le délai
  d'attente), pas de connexion, modèle qui a refusé, réponse coupée à sa limite de longueur (**Continuer** lui demande
  de poursuivre), ou limite de la requête atteinte (30 appels d'outils, 8 analyses, 5 propositions, 5 minutes,
  réglables).
- **Cartes de proposition.** Quand l'assistant veut modifier le morceau, il rédige une proposition et une carte
  apparaît dans la conversation : un titre, un résumé, les **parties** avec des cases à cocher (une partie qui supprime
  quelque chose est en rouge et placée en premier ; décocher une partie décoche celles qui en dépendent), **Ce qui
  change** (les lignes de la comparaison de deux versions : `+` ajouté, `-` supprimé, `~` modifié) et des pastilles de
  ce qu'elle touche (cliquez-en une pour la sélectionner dans le morceau). **Pré-écoute** essaie les parties cochées
  dans le morceau sans les garder : l'arrangement, le rack et la console les montrent et la lecture les joue ; **Fin de
  la pré-écoute**, ou toute modification de votre part, remet le morceau comme il était, et la carte reste.
  **Accepter** place les parties cochées dans le morceau en une seule étape d'annulation nommée **Assistant : le
  titre** ; le menu Édition l'indique (**Annuler Assistant : Ligne de basse pour le drop**). **Rejeter** ferme la carte,
  qui reste dans la conversation et peut être rouverte. Une carte acceptée en partie reste ouverte pour le reste. Si le
  morceau a changé depuis la rédaction de la proposition et qu'elle s'applique encore, la carte le dit et montre les
  changements à jour ; si elle ne s'applique plus, la carte dit pourquoi et **Redemander** envoie l'échec et un résumé
  à jour à l'assistant. Pré-écoute et Accepter sont désactivés pendant l'enregistrement (la carte dit pourquoi) et
  fonctionnent pendant la lecture. Rien de ce que dit l'assistant ne modifie le morceau avant que vous acceptiez.
- **Lignes de basse et mélodies.** Demandez « une basse walking sous les accords » ou « une mélodie ascendante sur les
  mesures 9-16 » : l'assistant la fabrique avec les générateurs du programme et rédige une proposition qui la place sur
  une nouvelle piste de notes nommée **AI: ...**. La ligne de basse suit la piste d'accords du morceau, les accords lus
  dans un clip ou des accords que vous nommez, selon un motif (fondamentale, fondamentale et quinte, octave, walking,
  syncopé, ou sur la grosse caisse d'un clip de batterie), dans une tessiture et avec une densité. Les fondamentales
  tombent sur les changements d'accord, aucune note ne les franchit, et une ligne walking amène l'accord suivant par un
  demi-ton. La mélodie reste dans la gamme (la tonalité du morceau, ou une que vous nommez), suit un contour
  (ascendant, descendant, arche, vague, statique), répète un motif d'une à quatre mesures avec des variations,
  préfère les degrés conjoints aux sauts et répond à un saut par un retour conjoint, place le premier temps d'une
  mesure sur une note de l'accord aussi souvent que vous le demandez, et termine chaque phrase de quatre mesures sur un
  degré stable, la dernière sur la tonique. La même graine donne toujours les mêmes notes : « une autre prise » est
  une nouvelle graine, et une densité plus élevée ne fait qu'ajouter des notes. Rien n'atteint le morceau avant que
  vous acceptiez la carte.
- **Ce qu'il sait générer.** Pour une partie, l'assistant se sert de générateurs plutôt que d'écrire de longues listes
  de notes. Il sait écrire une **batterie** avec les règles du générateur de batterie (quatre temps au sol, beat
  cassé, demi-temps ou droit, avec densité, variation, breaks tous les quelques temps, accent et swing, sur les
  touches du kit que vous indiquez), une **progression d'accords** dans une tonalité et une ambiance avec
  conduite des voix (les douze ambiances de la roue d'accords, positions serrées, ouvertes ou larges, septièmes ou
  neuvièmes), et il donne aussi les symboles d'accords pour pouvoir les écrire dans la piste d'accords. Il sait écrire un
  **arpège** en faisant jouer l'Arpégiateur, hors ligne, sur votre piste d'accords, des symboles d'accords ou les
  notes d'un clip, avec le mode, la vitesse, les octaves, la durée, le swing, la graine aléatoire et le motif de pas
  (silences, liaisons, accents) de l'appareil. Il peut passer
  un **outil de notes** (quantification, humanisation, courbes de vélocité, transposition dans la gamme, legato,
  altération aléatoire) sur une copie d'un clip, et consulter la **théorie** (les notes d'une gamme ou d'un accord,
  les chiffrages romains, les accords qui peuvent suivre un accord, la tonalité d'un clip). Un générateur ne fait que
  rédiger des notes, la même graine donne toujours les mêmes notes, et le morceau ne change pas avant que vous
  acceptiez une proposition. Les notes générées arrivent sur une nouvelle voie de notes de la piste, nommée **AI:
  la partie**, sans toucher à vos propres clips ; une variation d'un clip existant arrive comme prise au-dessus de ce
  clip, votre original restant dans le groupe de prises en dessous ; une partie pour une piste qui n'existe pas encore
  vient avec un nouvel instrument intégré.
- **Votre bibliothèque.** Demandez « un preset de nappe chaude sur une nouvelle piste » ou « ajoute mon motif Kick 01 à
  la voie de batterie à la mesure 1 » : l'assistant cherche dans votre dossier de bibliothèque et dans le contenu
  d'usine, comme les sections Bibliothèque du navigateur les listent : patchs d'appareil, conteneurs, clips de notes et
  boucles audio, avec leurs noms, étiquettes, favoris et auteurs. Il trouve un élément par des mots, une `#étiquette`
  ou `fav`, et le désigne par un identifiant reçu pour cette conversation, jamais par un chemin de fichier (aucun
  chemin n'est envoyé). Il peut mettre un **patch d'un appareil intégré** sur un nouvel instrument (avec sa propre piste)
  ou un nouvel effet (sur les inserts d'une piste, après un autre effet ou sur le master), ou remplacer le son d'un
  appareil déjà dans le morceau (cette partie de la proposition est marquée comme retirant quelque chose, et
  **Annuler** rend l'ancien son), et il peut poser un **clip de notes** sur une voie de notes à une mesure. Il fait ce
  que fait un double-clic ou un glisser depuis le navigateur, donc un seul pas d'annulation couvre le tout. Un patch de
  plugin, un conteneur, un patch de plusieurs appareils et une boucle audio sont listés mais l'assistant ne les place
  pas : il vous le dit, et vous les chargez vous-même depuis la bibliothèque. Si un élément a été déplacé ou supprimé
  entre la question et la réponse, l'assistant en est informé et relit la bibliothèque ; une carte dont l'élément a
  disparu avant que vous acceptiez devient périmée.
- **Commandes.** Une proposition peut lancer quelques commandes du programme sur les éléments qu'elle nomme, jamais sur
  ce que vous avez sélectionné : joindre, inverser, couper à une mesure, couper ou rétablir le son de clips et de
  voies, colorer clips, voies et pistes, et appliquer un outil de notes à tous les clips de notes d'une piste.
  Elles se pré-écoutent, s'acceptent et s'annulent avec le reste de la carte ; fichiers, réglages, fenêtres, transport,
  enregistrement, modules externes et annulation ne sont jamais lancés par l'assistant.
- **Routage et console.** L'assistant sait router autant qu'écrire. Demandez « envoie la batterie et la basse vers une
  nouvelle réverbération à -12 dB » : il met un effet intégré sur un retour d'envoi libre, règle les envois des pistes
  vers lui, et peut « mettre le compresseur de la basse en sidechain depuis la grosse caisse » en câblant la voie de la
  piste de grosse caisse à l'entrée sidechain du compresseur et en activant le sidechain (un Compresseur, une Porte, un EQ dynamique,
  un Outil sidechain ou la Space Reverb en ont une). Il sait créer un bus de groupe et y envoyer des pistes, passer une piste
  sur un bus ou la renvoyer au master, et câbler deux prises (ou couper un câble) en nommant l'appareil et la prise,
  avec les vérifications d'un câblage à la main : les types doivent correspondre, une entrée n'accepte qu'un câble et
  une boucle est refusée ; un refus lui revient en une phrase claire pour qu'il corrige sa proposition. Couper un câble
  qui existait déjà dans le morceau est marqué **destructif** sur la carte et listé en premier ; couper un câble que
  la même proposition a fait ne l'est pas. Il lit le routage dans le résumé du morceau (la voie de chaque piste, où
  elle joue, les bus, les retours et les sidechains) et les prises d'un appareil dans sa description. Le tout forme
  une seule étape d'annulation.
- **L'arrangement.** L'assistant sait modifier l'arrangement par mesures. Demandez « une intro de 8 mesures faite des 8
  premières mesures du couplet, avec 8 mesures insérées avant » : il ouvre les mesures, puis y copie les clips. Il peut
  copier ou déplacer les clips d'une plage de mesures vers une autre mesure (pour toutes les pistes, ou celles que vous
  nommez), dupliquer une section après elle-même ou à une mesure, ouvrir des mesures vides (tout ce qui suit se décale
  vers la fin, sur toutes les pistes, ainsi que les marqueurs, les sections et les changements de tempo et de mesure) et
  supprimer des mesures (le trou se referme). Ce sont les modifications que vous avez à la main : **Insérer des
  mesures aux repères** et **Supprimer les mesures aux repères**, et la copie d'une sélection de temps ; un clip qui franchit le
  début d'une plage est donc coupé à cet endroit, une copie prend la partie d'un clip située dans la plage et laisse
  l'original, et une piste figée refuse l'insertion et la suppression. Une copie emporte les clips, y compris les clips
  d'automation, mais pas la piste d'accords, les marqueurs, les sections ni les changements de tempo et de mesure ; une
  section dupliquée copie en revanche aussi ses accords (dans les places libres de la piste d'accords) et reçoit son propre marqueur de section, nommé comme l'original suivi de 2. Une copie
  posée sur des mesures qui contiennent déjà des clips se superpose à eux. Supprimer des mesures est marqué
  **destructif** sur la carte et listé en premier. L'assistant lit les mesures de chaque section sur la ligne SECTIONS
  du résumé du morceau. Le tout forme une seule étape d'annulation.
- **Construire un beat à partir d'une phrase.** Décrivez l'ensemble et l'assistant le planifie : il lit le morceau, puis
  prépare **une seule carte** avec une partie pour chaque élément (tempo et tonalité, une piste par instrument, les
  batteries, accords, basse, arpège ou mélodie générés, un bus ou un retour de réverbération avec les envois vers lui,
  un sidechain, des sections et un arrangement de base). Essayez « un beat boom-bap à 92 bpm en la mineur : batterie,
  basse, accords et un bus de réverbération », ou « une boucle house de 16 mesures avec une intro et un drop, une basse
  en sidechain et un arpège ». À quoi s'attendre : rien ne change dans le morceau pendant qu'il travaille ; la carte
  liste les parties dans l'ordre où elles se construisent, chacune avec une case. **Prévisualiser** joue les parties
  cochées pour de vrai, **Accepter** les met dans le morceau en une seule étape d'annulation, et vous pouvez d'abord
  décocher ce que vous ne voulez pas : décocher une piste décoche aussi ce qui en dépend (ses clips, ses envois, le bus
  dans lequel elle joue), et recocher une partie ramène ce dont elle a besoin. Une basse, une mélodie ou un arpège qui suit les accords utilise ceux que la carte s'apprête à écrire, si bien que les parties s'accordent avant que vous acceptiez ; une durée demandée (« une boucle de 16 mesures ») règle la fin du morceau. Une demande est limitée à 5 propositions,
  200 étapes et 4000 notes : pour un souhait très vaste, l'assistant construit l'essentiel et vous dit ce qu'il a laissé
  de côté ; redemandez le reste.
- **L'assistant lit le mix.** Demandez « comment sonne mon mix ? », « la basse se bat-elle avec le kick ? » ou « qu'est-ce
  qui ne va pas dans le grave ? » : l'assistant mesure le morceau avec les analyses du programme, sur une copie, et
  répond à partir des chiffres : Vérifier le mix (le niveau reçu par un compresseur ou un ampli, les pics les plus forts
  du master et les pistes qui les provoquent, le grave perdu en mono, les bas-médiums, une fondamentale ou une racine de
  basse trop faible), la carte de masquage (quelles pistes se couvrent, dans quelle bande et à quelles mesures), les
  indicateurs du master (sonie, plage, crête réelle, corrélation de phase, largeur, balance, les 31 bandes de tiers
  d'octave et l'équilibre tonal par rapport à la cible Équilibrée), le contrôle kick et basse, l'énergie de chaque
  section, les résonances du son d'une piste, les accords et la tonalité d'un clip audio, et les chiffres d'un bounce
  (rien n'est écrit sur le disque). Il n'entend jamais le morceau et ne change rien : ce qu'il dit vient de ces
  mesures, et il les cite. Chaque problème trouvé reçoit un court identifiant (**f1**, **f2**, ...) que l'assistant
  nomme dans sa réponse, pour que vous suiviez de quoi il parle. Une requête lance au plus 8 analyses et une analyse
  couvre au plus 64 mesures (une plage plus longue est coupée et le résultat le dit) ; les analyses tournent en arrière-
  plan, le programme reste donc réactif, et Stop les arrête. Un morceau qui contient des plug-ins tiers est analysé
  avec leurs doublures (silencieuses pour un instrument, le son direct pour un effet), et l'assistant le signale.
- **Les chiffres de chaque piste.** Pour une question comme « pourquoi mon grave est-il boueux ? », l'assistant lit pour chaque piste son niveau, son facteur de crête, sa largeur stéréo, sa corrélation, ce que la lecture mono fait de son grave et ses bandes par rapport au master, avec les pires paires de masquage et les mesures où elles se produisent, à partir du même rendu que Vérifier le mix (environ 3000 jetons de chiffres au plus : avec beaucoup de pistes les bandes sont d'abord regroupées, puis les pistes les plus faibles sont omises et il le dit).
- **Corriger ce que les analyses ont trouvé.** Quand Check Mix, la carte de masquage ou le contrôle kick et basse listent un constat avec une correction, l'assistant peut appliquer cette correction dans une proposition : les mêmes étapes que le bouton de correction du constat (un gain de réglage, une coupe des bas-médiums, le mono, un Clipper sur le master, une coupe dynamique, une correction de phase), sur des appareils intégrés seulement, et sans jamais rien supprimer. Chacune est un élément à part, vous acceptez celles que vous voulez ; si le morceau a changé depuis l'analyse, l'assistant en est informé et relance l'analyse.
- **Des chiffres avant et après.** Après avoir rédigé une proposition qui change le son, l'assistant peut la mesurer : il rend votre morceau deux fois hors ligne, sur les mesures qu'il choisit (jusqu'à trois minutes de morceau), une fois tel qu'il est et une fois avec la proposition appliquée sur une copie, sur un thread de fond : rien ne joue, le morceau n'est pas touché et le programme reste réactif. Il lit la sonie intégrée du master, la crête vraie, la plage de sonie, la corrélation, la largeur et les 31 bandes de tiers d'octave, le niveau, la crête et les bandes des pistes que la proposition touche, et le score de masquage (de 0 à 1, comme dans la carte de masquage) des paires de pistes qu'elle touche. La carte montre alors les principaux chiffres sous **Mesuré** (`master -9.8 -> -10.1 LUFS`, `niveau t2 -15.0 -> -21.0 dB`, `masquage t2<-t1 0.71 -> 0.38`, où `t2<-t1` veut dire que la piste 1 couvre la piste 2), et l'assistant vous dit ce qu'ils signifient. Les chiffres disparaissent quand la proposition est révisée ou que le morceau change dessous. Les plugins qui ne sont pas intégrés sont remplacés par des substituts dans les deux rendus : leur son n'est pas dans les chiffres, et l'assistant le dit. Une mesure compte comme l'une des analyses de la requête.
- **Interroger l'assistant sur votre mix.** Décrivez le problème avec vos mots : « mon mix est boueux » ou « rends le
  drop plus fort sans écrêter ». L'assistant analyse le morceau avec le moins de mesures possible, vous dit en mots
  simples ce que disent les chiffres, puis prépare une carte de retouches avec les appareils du programme (une coupe sur
  la piste qui en couvre une autre, une bande d'égaliseur, un compresseur, le Stereo Tool, un Gain Tool et un Clipper sur
  le master, un fader, un panoramique ou un envoi), un élément pour chacune afin que vous décochiez ce que vous ne
  voulez pas. Il mesure ensuite sa propre carte et rapporte le résultat : **Mesuré** sur la carte montre le score de
  masquage, le volume ou le crête vraie avant et après, et sa réponse cite les mêmes chiffres. Il ne dit jamais
  qu'une chose s'est améliorée sans l'avoir mesuré. À quoi s'attendre : rien ne change pendant qu'il travaille ;
  **Pré-écoute** vous fait entendre la carte, **Accepter** la met dans le morceau en une seule étape d'annulation, et les
  chiffres sont un repère, pas un verdict : vous décidez à l'oreille.
- **Claude Code et les autres clients MCP.** Un client MCP que vous lancez sur cet ordinateur, comme Claude Code, peut
  travailler sur le morceau ouvert avec les outils de l'assistant : il lit le morceau, génère des notes, lance les
  analyses et prépare des propositions, et chaque proposition attend sous forme de carte dans le panneau Assistant que
  vous la prévisualisiez, l'acceptiez ou la refusiez. Il ne modifie jamais le morceau lui-même. Pour le connecter :
  1. Dans **Réglages > Assistant**, cochez **Laisser les clients MCP travailler sur le morceau ouvert** sous **Clients
     MCP** et répondez **Oui, j'accepte**. Cela marche sans fournisseur propre au programme ; le panneau Assistant
     s'affiche alors pour recevoir les cartes.
  2. Connectez le client une fois. Pour Claude Code, lancez la commande que montrent les réglages (**Copier la
     commande** la met dans le presse-papiers), par exemple sous Windows :
     `claude mcp add atomik-rack -- "C:\Program Files\Atomik Rack\atomik-mcp-bridge.exe"`.
     Tout autre client MCP prend le même programme dans sa configuration, par exemple dans un fichier `.mcp.json` :
     `{"mcpServers": {"atomik-rack": {"command": "C:\\Program Files\\Atomik Rack\\atomik-mcp-bridge.exe"}}}`
     (sous macOS le programme est `Atomik Rack.app/Contents/MacOS/atomik-mcp-bridge`, sous Linux `atomik-mcp-bridge` à
     côté d'`atomik`).
  3. Posez vos questions sur le morceau à Claude Code. Chaque outil qu'il utilise s'affiche comme une ligne discrète dans
     le panneau ; ce qu'il écrit reste dans Claude Code. Un client peut démarrer avant Atomik Rack : tant que le
     programme ne tourne pas avec le réglage coché, il n'a qu'un outil, `atomik_status`, qui dit quoi faire.

  `atomik-mcp-bridge` ne parle au programme que sur cet ordinateur (127.0.0.1), avec un secret refait à chaque démarrage
  et gardé dans `live-mcp.json` à côté de `settings.json`, que vous seul pouvez lire. Un client à la fois ; ses appels
  comptent dans les mêmes limites que les requêtes du panneau (au plus six requêtes par minute), et pendant qu'il
  travaille le panneau attend. Le client envoie ce qu'il lit à son propre fournisseur d'IA, selon les conditions de ce
  fournisseur ; **Anonymiser les noms** s'applique aussi à lui. Décochez le réglage pour fermer la connexion aussitôt.
- **Historique.** La conversation d'un projet est gardée dans le dossier de données du programme, au nom du fichier du
  projet (un morceau jamais enregistré la garde pour cette session), ou pas du tout avec **Ne rien garder** ;
  **Effacer** dans l'en-tête du panneau et **Effacer l'historique** dans les réglages la suppriment. Elle n'est jamais
  dans le fichier du projet.

## Confidentialité {#privacy}

Atomik Rack n'envoie rien sur l'utilisateur ni sur l'ordinateur. En dehors des téléchargements uniques de fichiers de
modèles, que seul l'utilisateur lance après une boîte de dialogue (les modèles de la main et les modèles de stems, rien
n'est envoyé avec eux), sa seule requête réseau en dehors de l'assistant (ci-dessous) est la vérification facultative d'une version plus récente (Aide >
Rechercher des mises à jour, et une fois par jour quand l'utilisateur a répondu Oui à la question du premier
démarrage) : une requête HTTPS vers la page du projet pour la liste des versions, qui ne porte que le nom et la version
du programme comme User-Agent. Rien n'est téléchargé ni installé, et tant que la question n'a pas reçu de réponse rien
n'est envoyé. Le fonctionnement est décrit dans [ARCHITECTURE.md](../ARCHITECTURE.md#the-update-check) ; le choix est
dans [DECISIONS.md](../DECISIONS.md#s-the-update-check).

L'assistant est désactivé tant que vous n'avez pas configuré un fournisseur (Claude, OpenAI, Ollama, LM Studio, un
serveur llama.cpp ou toute autre adresse compatible OpenAI) et accepté ce qui lui est envoyé ; aucun n'est choisi à
votre place et rien n'est téléchargé. Une fois activé, chaque demande est une requête HTTPS vers l'adresse que vous avez
configurée (le simple `http` seulement vers cet ordinateur), qui porte votre message, un court résumé textuel du morceau
et les notes ou les chiffres que l'assistant demande. Elle ne porte jamais d'audio, sauf si vous l'activez pour une seule
demande, ni chemins de fichiers, états de plugins, auteur, e-mail ou adresse web des infos du morceau, ni rien sur
l'ordinateur. Votre clé est conservée dans le coffre de clés du système (ou pour cette session seulement, quand il n'y en
a pas) et n'est jamais écrite dans un projet, un réglage, un journal ni le presse-papiers. Chaque demande est inscrite
dans le journal des envois, clé masquée, pour que vous lisiez exactement ce qui a quitté l'ordinateur, et chaque demande
affiche son coût. Ce que le fournisseur fait de la demande relève de ses propres conditions. Rien n'est mis en file d'attente ni
envoyé en arrière-plan.

## Pour les développeurs {#for-developers}

Les documents ci-dessous s'adressent à ceux qui compilent, étendent ou testent Atomik Rack.

| Document | Contenu |
|---|---|
| [BUILDING.md](../BUILDING.md) | Compiler depuis les sources sous Windows, macOS et Linux (et la version ASIO facultative), lancer les projets d'exemple, rendre avec `atomik-render`, les invariants stricts, la carte des crates et les vérifications que lance la CI. |
| [ARCHITECTURE.md](../ARCHITECTURE.md) | Les crates et leur règle de dépendance, le flux de données (du patch au WAV, ouverture d'un projet et synchronisation en direct, import, lecture, streaming, enregistrement, sauvegarde et rendu), le moteur, le modèle de threads, l'hébergement des plugins, le clavier, l'explorateur de fichiers, et la façon dont chaque invariant strict (sécurité temps réel, déterminisme, validité du graphe, originalité) est garanti. |
| [DEVICES.md](../DEVICES.md) | Référence de chaque appareil intégré : prises, paramètres, plages, comportement et limites. |
| [EXTENDING.md](../EXTENDING.md) | Écrire un nouvel appareil avec `atomik-device-sdk` : le contrat, les paramètres, les notes, les tests avec le banc d'essai, et une liste de contrôle. |
| [TESTING.md](../TESTING.md) | Lancer les contrôles de qualité et les tests, la garde d'allocation, les tests de déterminisme, les fichiers de référence et leur régénération, les tests de plugins, et les tests matériels et manuels. |
| [MCP.md](../MCP.md) | Le serveur `atomik-mcp` pour l'assurance qualité : comment le compiler et s'y connecter, ses outils (rendu, analyse et comparaison audio, une session d'application sans fenêtre avec commandes, saisie, textes et captures d'écran), les recettes de test qu'une modification doit suivre, et comment ajouter un outil. |
| [TAB.md](../TAB.md) | Le guide de la tablature de guitare : les 24 instruments et leurs accordages, l'import de Guitar Pro, MusicXML, de tablatures ASCII et de grilles d'accords, l'export en MusicXML, texte et PDF, l'éditeur de tablature, le panneau de grille d'accords, l'entraînement (vitesse, décompte, boucle, entraîneur de vitesse, écoute et notation), le manche, l'entraîneur d'accords, le son Plucked Strings, les exercices, le dépannage et un tableau des commandes. |
| [DEPENDENCIES.md](../DEPENDENCIES.md) | Les versions volontairement figées et pourquoi, les versions en double ignorées, les avis de sécurité ignorés avec leurs dates de revue, et la mise à jour trimestrielle. |
| [DECISIONS.md](../DECISIONS.md) | Le journal des décisions : les questions de conception qui touchent plusieurs chantiers (traitement par lots des plugins, licence ASIO, compensation de latence, format des patchs, modulation, nom des notes, cadence des formats et autres), avec les options, les conséquences et l'état de chacune. |
| [KEYBOARD.md](KEYBOARD.md) | La référence du clavier. Générée par `atomik --print-keymap --lang fr` ; un test la garde identique à la sortie du programme (la régénérer avec `ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-app --lib cli::`). |

Autres documents :

- [../../README.md](../../README.md) : vue d'ensemble, fonctionnalités, instructions pour compiler et lancer.
- [../../CONTRIBUTING.md](../../CONTRIBUTING.md) : la politique de travail original, la signature DCO, le déroulement
  et les règles.
- [../../ROADMAP.md](../../ROADMAP.md) : ce qui est prévu (des intentions, pas des promesses).
- [../../CHANGELOG.md](../../CHANGELOG.md) : les notes de version.
- [../../examples/README.md](../../examples/README.md) : les projets et patchs d'exemple.
- [../../SECURITY.md](../../SECURITY.md) et [../../CODE_OF_CONDUCT.md](../../CODE_OF_CONDUCT.md),
  [../../SUPPORT.md](../../SUPPORT.md).
- [RELEASING.md](../RELEASING.md) : comment une version est préparée, étiquetée et construite.
