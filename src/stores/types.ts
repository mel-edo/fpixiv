export interface Tag {
  name: string;
  translated_name: string | null;
}

export interface PageUrls {
  square_medium: string;
  medium: string;
  large: string;
  original: string;
}

export interface Artwork {
  id: number;
  title: string;
  user_id: number;
  user_name: string;
  tags: Tag[];
  width: number;
  height: number;
  page_count: number;
  pages: PageUrls[];
  total_bookmarks: number;
  total_view: number;
  is_ai_generated: boolean;
  is_bookmarked: boolean;
  create_date: string;
}
