import { getCollection } from "astro:content";
import { areas } from "../data/areas";

export const docsInOrder = async () =>
  (await getCollection("docs")).sort((a, b) => a.data.order - b.data.order);

// Area by area, then by order inside each area: the index, the sidebars and the pager all use this.
export const featuresInOrder = async () => {
  const rank = (area: string) => areas.findIndex((a) => a.id === area);
  return (await getCollection("features")).sort(
    (a, b) => rank(a.data.area) - rank(b.data.area) || a.data.order - b.data.order,
  );
};
