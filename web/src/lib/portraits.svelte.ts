// Pictures of the players' characters, made by the 3D map from their models (PNG
// data URLs, by entity id), for the party cards and character sheets. The map
// makes them, so they exist once it has drawn; until then the cards show the
// tileset's picture. Kept here, outside the map, so nothing else imports three.

export const portraits: Record<string, string> = $state({});
