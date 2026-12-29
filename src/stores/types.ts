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

export interface Comment {
  id: number;
  comment: string;
  date: string;
  user_id: number;
  user_name: string;
  user_avatar_url: string;
  has_replies: boolean;
}

export interface PaginatedArtworks {
  items: Artwork[];
  next_offset: string | null;
}

export interface PaginatedComments {
  items: Comment[];
  next_offset: string | null;
}

export interface AuthStatus {
  has_refresh_token: boolean;
  has_phpsessid: boolean;
  is_authenticated: boolean;
  user_id: number | null;
  user_name: string | null;
}

export type SearchTarget =
  | "partial_match_for_tags"
  | "exact_match_for_tags"
  | "title_and_caption";

export type SearchSort = "date_desc" | "date_asc" | "popular_desc";

export interface SearchParams {
  word: string;
  search_target?: SearchTarget;
  sort?: SearchSort;
  offset?: string | null;
}

export type PageFilter = "all" | "single_page" | "multi_page";
export type AspectFilter = "all" | "portrait" | "landscape" | "square";
export type SafetyFilter = "all" | "safe_only" | "r18_only";

export interface LocalFilters {
  hide_ai: boolean;
  min_bookmarks: number | null;
  page_filter: PageFilter;
  aspect_ratio: AspectFilter;
  safety: SafetyFilter;
  exact_tag_match: boolean;
}

export interface QueryPreset {
  id: number;
  name: string;
  query_text: string;
  created_at: number;
}
